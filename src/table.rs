//! Tables (cargo feature `table`): `<table>` and the CSS `display: table*` family, in both layout modes.
//!
//! A table is built as a small private Taffy tree. The table itself is a measured *leaf* (`L`) of the surrounding
//! layout: when the surrounding layout asks for its size we compute the column widths (CSS 2.1 "auto" and "fixed"
//! algorithms, simplified), lay every cell out at its final width, derive row heights and return the size. After the
//! outer layout has settled, `finalize` repeats this at the final size and writes the positions of every table box.
//! A flex wrapper (`W`) around the leaf gives block-level tables their shrink-to-fit width.
// table: this module is a child of `layout` (see the `#[path]` declaration there) so it can reuse its private items.

use super::{measure_box, BoxKind, Builder, LBox};
use crate::css::{parse_len, Declaration, Len, LenCtx, Rgba};
use crate::html::{Dom, NodeId, NodeKind};
use crate::style::*;
use crate::text::{TextBlock, TextEngine, WrapMode};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use taffy::{AvailableSpace, NodeId as TNode, Size, TaffyTree};

// ---------------------------------------------------------------------------------------------
// Style data
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TDisp {
    Table,
    InlineTable,
    Caption,
    /// 0 = body, 1 = header, 2 = footer
    RowGroup(u8),
    Row,
    Cell,
    Col,
    ColGroup,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VAl {
    Top,
    Middle,
    Bottom,
    Baseline,
}

/// Table-related computed values, present on elements whose `display` is a table type.
#[derive(Clone, Debug)]
pub struct TblStyle {
    pub disp: TDisp,
    pub collapse: bool,
    /// border-spacing (horizontal, vertical)
    pub spacing: (f32, f32),
    pub hide_empty: Option<bool>,
    pub cap_bottom: bool,
    pub fixed: bool,
    /// Explicit vertical-align (None = inherit from the row / group, default middle).
    pub valign: Option<VAl>,
}

fn parse_disp(v: &str) -> Option<TDisp> {
    Some(match v {
        "table" => TDisp::Table,
        "inline-table" => TDisp::InlineTable,
        "table-caption" => TDisp::Caption,
        "table-row-group" => TDisp::RowGroup(0),
        "table-header-group" => TDisp::RowGroup(1),
        "table-footer-group" => TDisp::RowGroup(2),
        "table-row" => TDisp::Row,
        "table-cell" => TDisp::Cell,
        "table-column" => TDisp::Col,
        "table-column-group" => TDisp::ColGroup,
        _ => return None,
    })
}

/// Called at the end of the cascade for every element: records the table display type and table properties.
pub fn finish(style: &mut Style, resolved: &[(String, String)], lctx: &LenCtx) {
    let mut disp = None;
    let mut t = TblStyle { disp: TDisp::Table, collapse: false, spacing: (0.0, 0.0), hide_empty: None, cap_bottom: false, fixed: false, valign: None };
    for (n, v) in resolved {
        let lv = v.trim().to_ascii_lowercase();
        match n.as_str() {
            "display" => disp = parse_disp(&lv),
            "border-collapse" => t.collapse = lv == "collapse",
            "border-spacing" => {
                let p: Vec<f32> = lv.split_whitespace().filter_map(|x| match parse_len(x, lctx) {
                    Some(Len::Px(p)) => Some(p.max(0.0)),
                    _ => None,
                }).collect();
                match p.len() {
                    1 => t.spacing = (p[0], p[0]),
                    2 => t.spacing = (p[0], p[1]),
                    _ => {}
                }
            }
            "empty-cells" => t.hide_empty = Some(lv == "hide"),
            "caption-side" => t.cap_bottom = lv.starts_with("bottom"),
            "table-layout" => t.fixed = lv == "fixed",
            "vertical-align" => {
                t.valign = match lv.as_str() {
                    "top" | "text-top" => Some(VAl::Top),
                    "middle" => Some(VAl::Middle),
                    "bottom" | "text-bottom" => Some(VAl::Bottom),
                    "baseline" | "sub" | "super" => Some(VAl::Baseline),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    if let Some(d) = disp {
        t.disp = d;
        style.tbl = Some(Rc::new(t));
    }
}

fn attr_len(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|n| format!("{n}%"));
    }
    v.trim_end_matches("px").trim().parse::<f32>().ok().filter(|n| *n >= 0.0).map(|n| format!("{n}px"))
}

/// Table user-agent defaults and legacy presentational attributes, appended after the base UA declarations.
pub fn with_ua(mut ua: Vec<Declaration>, dom: &Dom, id: NodeId, tag: &str) -> Vec<Declaration> {
    let mut push = |n: &str, v: &str| ua.push(Declaration { name: n.to_string(), value: v.to_string(), important: false });
    let a = |n: &str| dom.attr(id, n).map(|s| s.trim().to_string());
    let ancestor_table = || {
        let mut p = dom.nodes[id].parent;
        while let Some(i) = p {
            if dom.tag(i) == Some("table") {
                return Some(i);
            }
            p = dom.nodes[i].parent;
        }
        None
    };
    match tag {
        "table" => {
            push("display", "table");
            push("border-collapse", "separate");
            push("border-spacing", "2px");
            push("box-sizing", "border-box");
            if let Some(b) = a("border") {
                let n = if b.is_empty() { 1.0 } else { b.parse::<f32>().unwrap_or(0.0) };
                if n > 0.0 {
                    push("border-width", &format!("{n}px"));
                    push("border-style", "outset");
                    push("border-color", "gray");
                }
            }
            if let Some(v) = a("cellspacing").and_then(|v| attr_len(&v)) {
                push("border-spacing", &v);
            }
            if let Some(v) = a("width").and_then(|v| attr_len(&v)) {
                push("width", &v);
            }
            if let Some(v) = a("height").and_then(|v| attr_len(&v)) {
                push("height", &v);
            }
            if a("align").map(|v| v.eq_ignore_ascii_case("center")) == Some(true) {
                push("margin-left", "auto");
                push("margin-right", "auto");
            }
            if let Some(v) = a("bgcolor") {
                push("background-color", &v);
            }
        }
        "caption" => {
            push("display", "table-caption");
            push("text-align", "center");
        }
        "thead" => push("display", "table-header-group"),
        "tbody" => push("display", "table-row-group"),
        "tfoot" => push("display", "table-footer-group"),
        "col" => push("display", "table-column"),
        "colgroup" => push("display", "table-column-group"),
        "tr" | "td" | "th" => {
            if tag == "tr" {
                push("display", "table-row");
            } else {
                push("display", "table-cell");
                push("padding", "1px");
                if tag == "th" {
                    push("font-weight", "700");
                    push("text-align", "center");
                }
                if let Some(t) = ancestor_table() {
                    if let Some(p) = dom.attr(t, "cellpadding").and_then(attr_len) {
                        push("padding", &p);
                    }
                    if dom.attr(t, "border").map(|b| b.trim().is_empty() || b.trim().parse::<f32>().unwrap_or(0.0) > 0.0) == Some(true) {
                        push("border-width", "1px");
                        push("border-style", "inset");
                        push("border-color", "gray");
                    }
                }
                if a("nowrap").is_some() {
                    push("white-space", "nowrap");
                }
            }
            if let Some(v) = a("width").and_then(|v| attr_len(&v)) {
                push("width", &v);
            }
            if let Some(v) = a("height").and_then(|v| attr_len(&v)) {
                push("height", &v);
            }
        }
        _ => {}
    }
    if matches!(tag, "tr" | "td" | "th" | "thead" | "tbody" | "tfoot" | "col" | "colgroup") {
        if let Some(v) = a("align") {
            let v = v.to_ascii_lowercase();
            match v.as_str() {
                "left" | "right" | "center" | "justify" => push("text-align", &v),
                "middle" => push("text-align", "center"),
                _ => {}
            }
        }
        if let Some(v) = a("valign") {
            let v = v.to_ascii_lowercase();
            if matches!(v.as_str(), "top" | "middle" | "bottom" | "baseline") {
                push("vertical-align", &v);
            }
        }
        if let Some(v) = a("bgcolor") {
            push("background-color", &v);
        }
    }
    ua
}

// ---------------------------------------------------------------------------------------------
// Host abstraction (default layout builder / standards-mode builder)
// ---------------------------------------------------------------------------------------------

pub trait Host {
    /// Starts building into a fresh private tree. Returns a token for `end`.
    fn begin(&mut self) -> (TaffyTree<usize>, usize);
    /// Finishes: returns the private tree and the boxes created inside it.
    fn end(&mut self, token: (TaffyTree<usize>, usize)) -> (TaffyTree<usize>, Vec<usize>);
    fn mk(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str) -> usize;
    /// Child boxes for the content of a table cell / caption.
    fn content(&mut self, style: &Rc<Style>, kids: &[NodeId]) -> Vec<usize>;
    fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style));
    fn skipped(&self, id: NodeId) -> bool;
    fn bx(&mut self, i: usize) -> &mut LBox;
    fn std(&self) -> bool;
    /// Whether the element's parent is a flex or grid container (the table then fills its cell like a flex item).
    fn parent_is_flex(&self, id: NodeId) -> bool;
}

/// Layout driver used while measuring / finalizing a table's private tree.
pub trait Run {
    fn run(&mut self, tree: &mut TaffyTree<usize>, node: TNode, avail: Size<AvailableSpace>);
    /// Copies the layout of `members` out of `tree` into the boxes (and finalizes inline content).
    fn read(&mut self, tree: &TaffyTree<usize>, members: &[usize]);
    fn lbox(&mut self, i: usize) -> &mut LBox;
}

/// Tables nested deeper than this are laid out as blocks. No page has them, and every level takes a lot of stack.
const MAX_NESTED: usize = 100;

thread_local! {
    static REG: RefCell<HashMap<usize, Table>> = RefCell::new(HashMap::new());
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn reset() {
    REG.with(|r| r.borrow_mut().clear());
    DEPTH.with(|d| d.set(0));
}

pub fn is_table(idx: usize) -> bool {
    REG.with(|r| r.borrow().contains_key(&idx))
}

// ---------------------------------------------------------------------------------------------
// Table data
// ---------------------------------------------------------------------------------------------

struct Cell {
    bx: usize,
    node: TNode,
    r: usize,
    c: usize,
    rs: usize,
    cs: usize,
    valign: VAl,
    spec_w: Len,
    spec_h: Len,
    /// horizontal / vertical padding + border (border-box minus content-box)
    inset_h: f32,
    inset_v: f32,
    content_box: bool,
    /// first-line baseline offset from the cell's top border edge
    base: f32,
    pad_top: f32,
    min_w: f32,
    max_w: f32,
    proxies: Vec<usize>,
    /// The Taffy style the cell was built with. Aligning its content changes the live one.
    built: Option<taffy::Style>,
}

struct Cap {
    min_h: f32,
    bx: usize,
    node: TNode,
    bottom: bool,
}

#[derive(Clone, Default)]
struct Geom {
    colw: Vec<f32>,
    rowh: Vec<f32>,
    nat_h: f32,
    cap_top: f32,
    cap_bot: f32,
    cap_h: Vec<f32>,
    row_base: Vec<f32>,
}

struct Table {
    tree: TaffyTree<usize>,
    members: Vec<usize>,
    cells: Vec<Cell>,
    caps: Vec<Cap>,
    t_box: usize,
    ncols: usize,
    nrows: usize,
    col_spec: Vec<Len>,
    row_h: Vec<f32>,
    collapse: bool,
    sp: (f32, f32),
    fixed: bool,
    w_specified: bool,
    /// T border + padding (top, right, bottom, left)
    inset: [f32; 4],
    nested: bool,
    measured: bool,
    colmin: Vec<f32>,
    colmax: Vec<f32>,
    colpct: Vec<f32>,
    colfix: Vec<f32>,
    colinset: Vec<f32>,
    cache: Option<(i64, Rc<Geom>)>,
}

impl Table {
    fn chrome_w(&self) -> f32 {
        let gaps = if self.collapse { 0.0 } else { self.sp.0 * (self.ncols + 1) as f32 };
        self.inset[1] + self.inset[3] + gaps
    }
    fn gaps_v(&self) -> f32 {
        if self.collapse {
            0.0
        } else {
            self.sp.1 * (self.nrows + 1) as f32
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------------------------

struct CellSrc {
    id: Option<NodeId>,
    nodes: Vec<NodeId>,
}
struct RowSrc {
    id: Option<NodeId>,
    cells: Vec<CellSrc>,
}
struct GroupSrc {
    id: Option<NodeId>,
    rows: Vec<RowSrc>,
}

fn is_blank_text(dom: &Dom, id: NodeId) -> bool {
    matches!(&dom.nodes[id].kind, NodeKind::Text(t) if t.chars().all(|c| c.is_ascii_whitespace()))
}

fn disp_of(styles: &[Option<Rc<Style>>], id: NodeId) -> Option<TDisp> {
    styles[id].as_ref().and_then(|s| s.tbl.as_ref()).map(|t| t.disp)
}

fn px_of(l: Len) -> f32 {
    match l {
        Len::Px(p) => p,
        _ => 0.0,
    }
}

fn plain_style(s: &Style) -> Style {
    let mut c = s.clone();
    c.margin = [Len::Px(0.0); 4];
    c.width = Len::Auto;
    c.height = Len::Auto;
    c.min_width = Len::Auto;
    c.min_height = Len::Auto;
    c.max_width = Len::Auto;
    c.max_height = Len::Auto;
    c.position = Position::Static;
    c.inset = [Len::Auto; 4];
    c.flex_grow = 0.0;
    c.flex_shrink = 1.0;
    c.flex_basis = Len::Auto;
    c.order = 0;
    c.aspect_ratio = None;
    c.tbl = None;
    c
}

/// A box that only paints the background of a row / group / column behind one cell.
fn proxy_style(s: &Style) -> Style {
    let mut c = plain_style(s);
    c.border_width = [0.0; 4];
    c.border_style = [BorderStyle::None; 4];
    c.padding = [Len::Px(0.0); 4];
    c.box_shadow = vec![];
    c.radius = [(Len::Px(0.0), Len::Px(0.0)); 4];
    c.overflow_hidden = false;
    c.opacity = 1.0;
    c.transform = vec![];
    c.fx = None;
    c.ext = None;
    c.grid = None;
    c
}

fn has_bg(s: &Style) -> bool {
    s.background_color.a > 0.0 || !s.bg_images.is_empty()
}

fn num_attr(dom: &Dom, id: NodeId, name: &str) -> Option<usize> {
    dom.attr(id, name).and_then(|v| v.trim().parse::<i64>().ok()).map(|n| n.max(0) as usize)
}

fn collect_cells(h: &dyn Host, dom: &Dom, styles: &[Option<Rc<Style>>], kids: &[NodeId]) -> Vec<CellSrc> {
    let mut out = vec![];
    let mut anon: Vec<NodeId> = vec![];
    let flush = |anon: &mut Vec<NodeId>, out: &mut Vec<CellSrc>| {
        if anon.iter().any(|&n| !is_blank_text(dom, n)) {
            out.push(CellSrc { id: None, nodes: std::mem::take(anon) });
        } else {
            anon.clear();
        }
    };
    for &k in kids {
        match &dom.nodes[k].kind {
            NodeKind::Text(_) => anon.push(k),
            NodeKind::Element { .. } => {
                if h.skipped(k) {
                    continue;
                }
                if disp_of(styles, k) == Some(TDisp::Cell) {
                    flush(&mut anon, &mut out);
                    out.push(CellSrc { id: Some(k), nodes: dom.nodes[k].children.clone() });
                } else {
                    anon.push(k);
                }
            }
            _ => {}
        }
    }
    flush(&mut anon, &mut out);
    out
}

fn collect_rows(h: &dyn Host, dom: &Dom, styles: &[Option<Rc<Style>>], kids: &[NodeId]) -> Vec<RowSrc> {
    let mut rows = vec![];
    let mut loose: Vec<NodeId> = vec![];
    let flush = |loose: &mut Vec<NodeId>, rows: &mut Vec<RowSrc>, h: &dyn Host| {
        if loose.iter().any(|&n| !is_blank_text(dom, n)) {
            let cells = collect_cells(h, dom, styles, loose);
            if !cells.is_empty() {
                rows.push(RowSrc { id: None, cells });
            }
        }
        loose.clear();
    };
    for &k in kids {
        match &dom.nodes[k].kind {
            NodeKind::Element { .. } if disp_of(styles, k) == Some(TDisp::Row) && !h.skipped(k) => {
                flush(&mut loose, &mut rows, h);
                let cells = collect_cells(h, dom, styles, &dom.nodes[k].children);
                rows.push(RowSrc { id: Some(k), cells });
            }
            NodeKind::Element { .. } if h.skipped(k) => {}
            NodeKind::Element { .. } | NodeKind::Text(_) => loose.push(k),
            _ => {}
        }
    }
    flush(&mut loose, &mut rows, h);
    rows
}

// ---- collapsed borders ----

#[derive(Clone, Copy)]
struct Edge {
    w: f32,
    st: BorderStyle,
    c: Rgba,
    pr: u8,
}

fn style_rank(s: BorderStyle) -> u8 {
    match s {
        BorderStyle::Double => 8,
        BorderStyle::Solid => 7,
        BorderStyle::Dashed => 6,
        BorderStyle::Dotted => 5,
        BorderStyle::Ridge => 4,
        BorderStyle::Outset => 3,
        BorderStyle::Groove => 2,
        BorderStyle::Inset => 1,
        _ => 0,
    }
}

fn edge_of(s: &Style, side: usize, pr: u8) -> Option<Edge> {
    if s.border_style[side] == BorderStyle::None || s.border_width[side] <= 0.0 {
        return None;
    }
    Some(Edge { w: s.border_width[side], st: s.border_style[side], c: s.border_color[side], pr })
}

fn merge(slot: &mut Option<Edge>, e: Option<Edge>) {
    let Some(e) = e else { return };
    let win = match slot {
        None => true,
        Some(o) => e.w > o.w || (e.w == o.w && (style_rank(e.st) > style_rank(o.st) || (style_rank(e.st) == style_rank(o.st) && e.pr > o.pr))),
    };
    if win {
        *slot = Some(e);
    }
}

fn best(it: impl Iterator<Item = Option<Edge>>) -> Option<Edge> {
    let mut b = None;
    for e in it {
        merge(&mut b, e);
    }
    b
}

struct Placed {
    src: usize, // index into the flat cell source list
    r: usize,
    c: usize,
    rs: usize,
    cs: usize,
}

pub fn build<H: Host>(h: &mut H, dom: &Dom, styles: &[Option<Rc<Style>>], id: NodeId) -> Option<usize> {
    if DEPTH.with(|d| d.get()) >= MAX_NESTED {
        return None;
    }
    let style = styles[id].clone()?;
    let tb = style.tbl.clone()?;
    let (tstyle, ttbl, children): (Rc<Style>, Rc<TblStyle>, Vec<NodeId>) = match tb.disp {
        TDisp::Table | TDisp::InlineTable => (style.clone(), tb.clone(), dom.nodes[id].children.clone()),
        _ => {
            // A table-internal element outside a table: wrap it in an anonymous table.
            let mut s = Style::inherit_from(&style);
            s.tbl = None;
            let t = TblStyle { disp: TDisp::Table, collapse: false, spacing: (0.0, 0.0), hide_empty: None, cap_bottom: false, fixed: false, valign: None };
            (Rc::new(s), Rc::new(t), vec![id])
        }
    };
    let collapse = ttbl.collapse;
    let sp = if collapse { (0.0, 0.0) } else { ttbl.spacing };

    // ---- structure ----
    let mut caps_src: Vec<NodeId> = vec![];
    let mut col_src: Vec<(Len, usize, Vec<Rc<Style>>)> = vec![]; // (width, span, group/col styles with backgrounds)
    let mut groups: Vec<(u8, GroupSrc)> = vec![];
    let mut loose: Vec<NodeId> = vec![];
    let mut implicit: Vec<GroupSrc> = vec![];
    let flush_loose = |h: &dyn Host, loose: &mut Vec<NodeId>, implicit: &mut Vec<GroupSrc>| {
        if !loose.is_empty() {
            let rows = collect_rows(h, dom, styles, loose);
            if !rows.is_empty() {
                implicit.push(GroupSrc { id: None, rows });
            }
            loose.clear();
        }
    };
    // Keep source order between implicit bodies and explicit groups.
    let mut order: Vec<(u8, usize)> = vec![]; // (kind, index into groups)
    for &k in &children {
        match &dom.nodes[k].kind {
            NodeKind::Element { .. } => {
                if h.skipped(k) {
                    continue;
                }
                match disp_of(styles, k) {
                    Some(TDisp::Caption) => caps_src.push(k),
                    Some(TDisp::ColGroup) => {
                        let gs = styles[k].clone().unwrap();
                        let kids: Vec<NodeId> = dom.nodes[k].children.iter().copied().filter(|&c| disp_of(styles, c) == Some(TDisp::Col)).collect();
                        if kids.is_empty() {
                            let span = num_attr(dom, k, "span").unwrap_or(1).clamp(1, 1000);
                            col_src.push((gs.width, span, if has_bg(&gs) { vec![gs] } else { vec![] }));
                        } else {
                            for c in kids {
                                let cs = styles[c].clone().unwrap();
                                let span = num_attr(dom, c, "span").unwrap_or(1).clamp(1, 1000);
                                let mut bgs = vec![];
                                if has_bg(&gs) {
                                    bgs.push(gs.clone());
                                }
                                if has_bg(&cs) {
                                    bgs.push(cs.clone());
                                }
                                col_src.push((cs.width, span, bgs));
                            }
                        }
                    }
                    Some(TDisp::Col) => {
                        let cs = styles[k].clone().unwrap();
                        let span = num_attr(dom, k, "span").unwrap_or(1).clamp(1, 1000);
                        col_src.push((cs.width, span, if has_bg(&cs) { vec![cs] } else { vec![] }));
                    }
                    Some(TDisp::RowGroup(kind)) => {
                        flush_loose(&*h, &mut loose, &mut implicit);
                        for g in implicit.drain(..) {
                            order.push((0, groups.len()));
                            groups.push((0, g));
                        }
                        let rows = collect_rows(&*h, dom, styles, &dom.nodes[k].children);
                        order.push((kind, groups.len()));
                        groups.push((kind, GroupSrc { id: Some(k), rows }));
                    }
                    _ => loose.push(k),
                }
            }
            NodeKind::Text(_) => loose.push(k),
            _ => {}
        }
    }
    flush_loose(&*h, &mut loose, &mut implicit);
    for g in implicit.drain(..) {
        order.push((0, groups.len()));
        groups.push((0, g));
    }
    // header groups first, then bodies in source order, footers last
    let mut seq: Vec<usize> = vec![];
    for want in [1u8, 0, 2] {
        for &(k, gi) in &order {
            if k == want {
                seq.push(gi);
            }
        }
    }

    // ---- grid assignment ----
    struct FlatRow {
        id: Option<NodeId>,
        group: usize, // position in `seq`
        end: usize,   // row index one past the group's last row
    }
    let mut flat_rows: Vec<FlatRow> = vec![];
    let mut flat_cells: Vec<(&CellSrc, usize)> = vec![]; // (source, flat row)
    for (sq, &gi) in seq.iter().enumerate() {
        let start = flat_rows.len();
        let n = groups[gi].1.rows.len();
        for row in &groups[gi].1.rows {
            let ri = flat_rows.len();
            flat_rows.push(FlatRow { id: row.id, group: sq, end: start + n });
            for c in &row.cells {
                flat_cells.push((c, ri));
            }
        }
    }
    let nrows = flat_rows.len();
    let mut occ: Vec<Vec<bool>> = vec![vec![]; nrows];
    let mut placed: Vec<Placed> = vec![];
    for (i, (src, r)) in flat_cells.iter().enumerate() {
        let (mut cs, mut rs) = (1usize, 1usize);
        if let Some(cid) = src.id {
            cs = num_attr(dom, cid, "colspan").unwrap_or(1).clamp(1, 1000);
            rs = match num_attr(dom, cid, "rowspan") {
                Some(0) => flat_rows[*r].end - *r,
                Some(n) => n.clamp(1, 65534),
                None => 1,
            };
        }
        rs = rs.min(flat_rows[*r].end - *r).max(1);
        let mut c = 0;
        loop {
            if occ[*r].get(c).copied().unwrap_or(false) {
                c += 1;
            } else {
                break;
            }
        }
        for rr in *r..*r + rs {
            if occ[rr].len() < c + cs {
                occ[rr].resize(c + cs, false);
            }
            for cc in c..c + cs {
                occ[rr][cc] = true;
            }
        }
        placed.push(Placed { src: i, r: *r, c, rs, cs });
    }
    let mut ncols = placed.iter().map(|p| p.c + p.cs).max().unwrap_or(0);
    let mut col_spec: Vec<Len> = vec![];
    let mut col_bgs: Vec<Vec<Rc<Style>>> = vec![];
    for (w, span, bgs) in &col_src {
        for _ in 0..*span {
            col_spec.push(*w);
            col_bgs.push(bgs.clone());
        }
    }
    ncols = ncols.max(col_spec.len());
    col_spec.resize(ncols, Len::Auto);
    col_bgs.resize(ncols, vec![]);
    if nrows == 0 && caps_src.is_empty() {
        return None;
    }

    // ---- collapsed border resolution ----
    let cell_style_of = |p: &Placed| -> Option<Rc<Style>> { flat_cells[p.src].0.id.and_then(|c| styles[c].clone()) };
    let mut cell_borders: Vec<Option<([f32; 4], [BorderStyle; 4], [Rgba; 4])>> = vec![None; placed.len()];
    let mut t_border = tstyle.border_width;
    let mut t_bstyle = tstyle.border_style;
    let mut t_bcolor = tstyle.border_color;
    if collapse && nrows > 0 && ncols > 0 {
        let mut hs: Vec<Vec<Option<Edge>>> = vec![vec![None; ncols]; nrows + 1];
        let mut vs: Vec<Vec<Option<Edge>>> = vec![vec![None; ncols + 1]; nrows];
        // table
        for c in 0..ncols {
            merge(&mut hs[0][c], edge_of(&tstyle, 0, 1));
            merge(&mut hs[nrows][c], edge_of(&tstyle, 2, 1));
        }
        for r in 0..nrows {
            merge(&mut vs[r][0], edge_of(&tstyle, 3, 1));
            merge(&mut vs[r][ncols], edge_of(&tstyle, 1, 1));
        }
        // row groups and rows
        let mut gi = 0;
        while gi < nrows {
            let g = flat_rows[gi].group;
            let end = flat_rows[gi].end;
            if let Some(gid) = groups[seq[g]].1.id {
                if let Some(gs) = &styles[gid] {
                    for c in 0..ncols {
                        merge(&mut hs[gi][c], edge_of(gs, 0, 3));
                        merge(&mut hs[end][c], edge_of(gs, 2, 3));
                    }
                    for r in gi..end {
                        merge(&mut vs[r][0], edge_of(gs, 3, 3));
                        merge(&mut vs[r][ncols], edge_of(gs, 1, 3));
                    }
                }
            }
            gi = end.max(gi + 1);
        }
        for (r, fr) in flat_rows.iter().enumerate() {
            if let Some(rs) = fr.id.and_then(|i| styles[i].clone()) {
                for c in 0..ncols {
                    merge(&mut hs[r][c], edge_of(&rs, 0, 4));
                    merge(&mut hs[r + 1][c], edge_of(&rs, 2, 4));
                }
                merge(&mut vs[r][0], edge_of(&rs, 3, 4));
                merge(&mut vs[r][ncols], edge_of(&rs, 1, 4));
            }
        }
        for p in &placed {
            let Some(cs_) = cell_style_of(p) else { continue };
            for c in p.c..p.c + p.cs {
                merge(&mut hs[p.r][c], edge_of(&cs_, 0, 5));
                merge(&mut hs[p.r + p.rs][c], edge_of(&cs_, 2, 5));
            }
            for r in p.r..p.r + p.rs {
                merge(&mut vs[r][p.c], edge_of(&cs_, 3, 5));
                merge(&mut vs[r][p.c + p.cs], edge_of(&cs_, 1, 5));
            }
        }
        let none = (0.0, BorderStyle::None, Rgba::TRANSPARENT);
        let tup = |e: Option<Edge>| e.map(|e| (e.w, e.st, e.c)).unwrap_or(none);
        let half_after = |w: f32| (w / 2.0).floor(); // the part belonging to the box before the line
        let half_before = |w: f32| w - (w / 2.0).floor(); // the part belonging to the box after the line
        for (i, p) in placed.iter().enumerate() {
            let top = tup(best(hs[p.r][p.c..p.c + p.cs].iter().copied()));
            let bottom = tup(best(hs[p.r + p.rs][p.c..p.c + p.cs].iter().copied()));
            let left = tup(best((p.r..p.r + p.rs).map(|r| vs[r][p.c])));
            let right = tup(best((p.r..p.r + p.rs).map(|r| vs[r][p.c + p.cs])));
            cell_borders[i] = Some((
                [half_before(top.0), half_after(right.0), half_after(bottom.0), half_before(left.0)],
                [top.1, right.1, bottom.1, left.1],
                [top.2, right.2, bottom.2, left.2],
            ));
        }
        // table's own half of the outer edges
        let top = tup(best(hs[0].iter().copied()));
        let bottom = tup(best(hs[nrows].iter().copied()));
        let left = tup(best((0..nrows).map(|r| vs[r][0])));
        let right = tup(best((0..nrows).map(|r| vs[r][ncols])));
        t_border = [half_after(top.0), half_before(right.0), half_before(bottom.0), half_after(left.0)];
        t_bstyle = [top.1, right.1, bottom.1, left.1];
        t_bcolor = [top.2, right.2, bottom.2, left.2];
    }

    // ---- boxes in the table's private tree ----
    DEPTH.with(|d| d.set(d.get() + 1));
    let token = h.begin();
    let mut cells: Vec<Cell> = vec![];
    let std = h.std();
    // captions
    let mut caps: Vec<Cap> = vec![];
    for &cid in &caps_src {
        let Some(cst) = styles[cid].clone() else { continue };
        let kids = dom.nodes[cid].children.clone();
        let ch = h.content(&cst, &kids);
        let bs = Rc::new(plain_style(&cst));
        let bx = h.mk(bs, BoxKind::Container, ch, "caption");
        if std {
            h.patch(bx, &mut |t| t.display = taffy::Display::Block);
        }
        let node = h.bx(bx).node;
        let min_h = match cst.height {
            Len::Px(p) => if cst.border_box { p } else { p + px_of(cst.padding[0]) + px_of(cst.padding[2]) + cst.border_width[0] + cst.border_width[2] },
            _ => 0.0,
        };
        caps.push(Cap { min_h, bx, node, bottom: cst.tbl.as_ref().map(|t| t.cap_bottom).unwrap_or(false) || ttbl.cap_bottom });
    }
    // layered background proxies: colgroup/col, row group, row
    let mut layers: [Vec<usize>; 3] = [vec![], vec![], vec![]];
    let mut cell_proxies: Vec<Vec<(usize, usize)>> = vec![vec![]; placed.len()]; // (layer, box)
    for (i, p) in placed.iter().enumerate() {
        let mut want: Vec<(usize, Rc<Style>)> = vec![];
        for s in &col_bgs[p.c] {
            want.push((0, s.clone()));
        }
        let fr = &flat_rows[p.r];
        if let Some(gid) = groups[seq[fr.group]].1.id {
            if let Some(gs) = &styles[gid] {
                if has_bg(gs) {
                    want.push((1, gs.clone()));
                }
            }
        }
        if let Some(rs) = fr.id.and_then(|i| styles[i].clone()) {
            if has_bg(&rs) {
                want.push((2, rs));
            }
        }
        for (layer, s) in want {
            let b = h.mk(Rc::new(proxy_style(&s)), BoxKind::Container, vec![], "tr-bg");
            cell_proxies[i].push((layer, b));
        }
    }
    // cells
    let tbl_valign = |id: Option<NodeId>| id.and_then(|i| styles[i].as_ref()).and_then(|s| s.tbl.as_ref()).and_then(|t| t.valign);
    let mut cell_order: Vec<usize> = (0..placed.len()).collect();
    cell_order.sort_by_key(|&i| (placed[i].r, placed[i].c));
    for &i in &cell_order {
        let p = &placed[i];
        let (src, _) = flat_cells[p.src];
        let cst: Rc<Style> = match src.id.and_then(|c| styles[c].clone()) {
            Some(s) => s,
            None => {
                let mut s = Style::inherit_from(&tstyle);
                s.padding = [Len::Px(1.0); 4];
                Rc::new(s)
            }
        };
        let fr = &flat_rows[p.r];
        let valign = tbl_valign(src.id)
            .or_else(|| tbl_valign(fr.id))
            .or_else(|| tbl_valign(groups[seq[fr.group]].1.id))
            .unwrap_or(VAl::Middle);
        let mut bs = plain_style(&cst);
        if let Some((bw, bst, bco)) = &cell_borders[i] {
            bs.border_width = *bw;
            bs.border_style = *bst;
            bs.border_color = *bco;
        }
        let kids: Vec<NodeId> = src.nodes.clone();
        let content = h.content(&cst, &kids);
        let empty = content.is_empty();
        let hide = cst.tbl.as_ref().and_then(|t| t.hide_empty).unwrap_or(ttbl.hide_empty.unwrap_or(false));
        if hide && empty && !collapse {
            bs.background_color = Rgba::TRANSPARENT;
            bs.bg_images = vec![];
            bs.border_color = [Rgba::TRANSPARENT; 4];
            bs.box_shadow = vec![];
        }
        let (spec_w, spec_h) = (cst.width, cst.height);
        let pad = |k: usize| px_of(bs.padding[k]);
        let inset_h = pad(1) + pad(3) + bs.border_width[1] + bs.border_width[3];
        let inset_v = pad(0) + pad(2) + bs.border_width[0] + bs.border_width[2];
        let lh = bs.line_height_px(1.21);
        let base = pad(0) + bs.border_width[0] + (lh - 1.21 * bs.font_size) / 2.0 + 0.969 * bs.font_size;
        let pad_top = pad(0);
        let content_box = !cst.border_box;
        let bx = h.mk(Rc::new(bs), BoxKind::Container, content, if src.id.is_some() { "td" } else { "td-anon" });
        if std {
            h.patch(bx, &mut |t| t.display = taffy::Display::Block);
        }
        let node = h.bx(bx).node;
        cells.push(Cell {
            bx,
            node,
            r: p.r,
            c: p.c,
            rs: p.rs,
            cs: p.cs,
            valign,
            spec_w,
            spec_h,
            inset_h,
            inset_v,
            content_box,
            base,
            pad_top,
            min_w: 0.0,
            max_w: 0.0,
            proxies: cell_proxies[i].iter().map(|x| x.1).collect(),
            built: None,
        });
        for &(layer, b) in &cell_proxies[i] {
            layers[layer].push(b);
        }
    }
    // the table box itself (background + border); children are set by hand
    let mut ts = (*tstyle).clone();
    ts.margin = [Len::Px(0.0); 4];
    ts.width = Len::Auto;
    ts.height = Len::Auto;
    ts.min_width = Len::Auto;
    ts.min_height = Len::Auto;
    ts.max_width = Len::Auto;
    ts.max_height = Len::Auto;
    ts.position = Position::Static;
    ts.inset = [Len::Auto; 4];
    ts.tbl = None;
    ts.opacity = 1.0;
    ts.transform = vec![];
    ts.fx = None;
    ts.ext = None;
    ts.border_width = t_border;
    ts.border_style = t_bstyle;
    ts.border_color = t_bcolor;
    if collapse {
        ts.padding = [Len::Px(0.0); 4];
    }
    let t_pad = [px_of(ts.padding[0]), px_of(ts.padding[1]), px_of(ts.padding[2]), px_of(ts.padding[3])];
    let inset = [t_border[0] + t_pad[0], t_border[1] + t_pad[1], t_border[2] + t_pad[2], t_border[3] + t_pad[3]];
    let t_box = h.mk(Rc::new(ts), BoxKind::Container, vec![], "table");
    {
        let mut kids: Vec<usize> = vec![];
        for l in &layers {
            kids.extend(l.iter().copied());
        }
        kids.extend(cells.iter().map(|c| c.bx));
        h.bx(t_box).children = kids;
    }
    let (tree, members) = h.end(token);
    DEPTH.with(|d| d.set(d.get() - 1));
    let nested = DEPTH.with(|d| d.get()) > 0;

    // ---- outer boxes: wrapper W (flex row) around the measured leaf L ----
    let inset_h = inset[1] + inset[3];
    let inset_v = inset[0] + inset[2];
    let mut ls = Style::inherit_from(&tstyle);
    ls.border_box = true;
    ls.width = match tstyle.width {
        Len::Px(p) if !tstyle.border_box => Len::Px(p + inset_h),
        l => l,
    };
    ls.height = match tstyle.height {
        Len::Px(p) if !tstyle.border_box => Len::Px(p + inset_v),
        l => l,
    };
    ls.min_width = tstyle.min_width;
    ls.max_width = tstyle.max_width;
    ls.min_height = tstyle.min_height;
    ls.max_height = tstyle.max_height;
    ls.margin = [Len::Px(0.0), if tstyle.margin[1] == Len::Auto { Len::Auto } else { Len::Px(0.0) }, Len::Px(0.0), if tstyle.margin[3] == Len::Auto { Len::Auto } else { Len::Px(0.0) }];
    ls.flex_shrink = 1.0;
    if h.parent_is_flex(id) {
        ls.flex_grow = 1.0;
    }
    let w_specified = tstyle.width != Len::Auto;
    let mut ws = (*tstyle).clone();
    ws.background_color = Rgba::TRANSPARENT;
    ws.bg_images = vec![];
    ws.border_width = [0.0; 4];
    ws.border_style = [BorderStyle::None; 4];
    ws.padding = [Len::Px(0.0); 4];
    ws.box_shadow = vec![];
    ws.radius = [(Len::Px(0.0), Len::Px(0.0)); 4];
    ws.overflow_hidden = false;
    ws.width = Len::Auto;
    ws.height = Len::Auto;
    ws.min_width = Len::Auto;
    ws.min_height = Len::Auto;
    ws.max_width = Len::Auto;
    ws.max_height = Len::Auto;
    ws.tbl = None;
    ws.display = Display::Flex;
    ws.flex_direction = Some(taffy::FlexDirection::Row);
    ws.flex_wrap = taffy::FlexWrap::NoWrap;
    ws.align_items = None;
    ws.justify_content = None;
    ws.gap = (Len::Px(0.0), Len::Px(0.0));
    ws.grid = None;
    if tstyle.margin[1] == Len::Auto {
        ws.margin[1] = Len::Px(0.0);
    }
    if tstyle.margin[3] == Len::Auto {
        ws.margin[3] = Len::Px(0.0);
    }
    if ttbl.disp == TDisp::InlineTable {
        // In a line the outer box takes percentages of the block around it, and the table fills that box.
        let pct = |l: Len| matches!(l, Len::Pct(_));
        for (outer, own, full) in [(&mut ws.width, &mut ls.width, Len::Pct(100.0)), (&mut ws.min_width, &mut ls.min_width, Len::Auto), (&mut ws.max_width, &mut ls.max_width, Len::Auto)] {
            if pct(*own) {
                (*outer, *own) = (*own, full);
                ls.flex_grow = 1.0;
            }
        }
    }
    // inline-table (and any atomic use) must not keep vertical margins on the leaf
    let placeholder = TextBlock::new(vec![], crate::style::TextAlign::Left, WrapMode::None, None, false, tstyle.font_size, tstyle.font_size);
    let leaf = h.mk(Rc::new(ls), BoxKind::Text(placeholder), vec![], "table-leaf");
    let wrapper = h.mk(Rc::new(ws), BoxKind::Container, vec![leaf], "table");
    h.patch(wrapper, &mut |t| {
        t.display = taffy::Display::Flex;
        t.flex_direction = taffy::FlexDirection::Row;
        t.align_items = taffy::AlignItems::STRETCH;
    });
    {
        let mut kids: Vec<usize> = vec![];
        kids.extend(caps.iter().filter(|c| !c.bottom).map(|c| c.bx));
        kids.push(t_box);
        kids.extend(caps.iter().filter(|c| c.bottom).map(|c| c.bx));
        h.bx(leaf).children = kids;
    }
    let row_h: Vec<f32> = {
        let mut v = vec![0.0f32; nrows];
        for (r, fr) in flat_rows.iter().enumerate() {
            if let Some(s) = fr.id.and_then(|i| styles[i].as_ref()) {
                if let Len::Px(p) = s.height {
                    v[r] = p;
                }
            }
        }
        v
    };
    let table = Table {
        tree,
        members,
        cells,
        caps,
        t_box,
        ncols,
        nrows,
        col_spec,
        row_h,
        collapse,
        sp,
        fixed: ttbl.fixed,
        w_specified,
        inset,
        nested,
        measured: false,
        colmin: vec![],
        colmax: vec![],
        colpct: vec![],
        colfix: vec![],
        colinset: vec![],
        cache: None,
    };
    REG.with(|r| r.borrow_mut().insert(leaf, table));
    Some(wrapper)
}

// ---------------------------------------------------------------------------------------------
// Measuring
// ---------------------------------------------------------------------------------------------

fn node_size(t: &TaffyTree<usize>, n: TNode) -> (f32, f32) {
    t.layout(n).map(|l| (l.size.width, l.size.height)).unwrap_or((0.0, 0.0))
}

impl Cell {
    /// Sets the outer size of the cell on its original style.
    fn resize(&mut self, tree: &mut TaffyTree<usize>, w: Option<f32>, h: Option<f32>) {
        let built = self.built.get_or_insert_with(|| tree.style(self.node).cloned().unwrap_or_default()).clone();
        let _ = tree.set_style(self.node, built);
        set_cell_size(tree, self.node, w, h);
    }
}

fn set_cell_size(tree: &mut TaffyTree<usize>, node: TNode, w: Option<f32>, h: Option<f32>) {
    if let Ok(st) = tree.style(node) {
        let mut st = st.clone();
        st.box_sizing = taffy::BoxSizing::BorderBox;
        st.size = Size { width: w.map(taffy::Dimension::length).unwrap_or(taffy::Dimension::auto()), height: h.map(taffy::Dimension::length).unwrap_or(taffy::Dimension::auto()) };
        let _ = tree.set_style(node, st);
    }
}

fn ensure_intrinsic<R: Run + ?Sized>(r: &mut R, d: &mut Table) {
    if d.measured {
        return;
    }
    d.measured = true;
    let n = d.ncols;
    for i in 0..d.cells.len() {
        let node = d.cells[i].node;
        d.cells[i].resize(&mut d.tree, None, None);
        r.run(&mut d.tree, node, Size { width: AvailableSpace::MinContent, height: AvailableSpace::MaxContent });
        let wmin = node_size(&d.tree, node).0;
        r.run(&mut d.tree, node, Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent });
        let wmax = node_size(&d.tree, node).0;
        d.cells[i].min_w = wmin;
        d.cells[i].max_w = wmax.max(wmin);
    }
    let mut cmin = vec![0.0f32; n];
    let mut cmax = vec![0.0f32; n];
    let mut cpct = vec![0.0f32; n];
    let mut cfix = vec![0.0f32; n];
    let mut cins = vec![0.0f32; n];
    for (c, s) in d.col_spec.iter().enumerate() {
        match s {
            Len::Px(p) => cfix[c] = *p,
            Len::Pct(p) => cpct[c] = *p,
            _ => {}
        }
    }
    let fixed_first_row = d.fixed && d.w_specified;
    let mut spanning: Vec<usize> = vec![];
    for (i, c) in d.cells.iter().enumerate() {
        if fixed_first_row && c.r != 0 {
            continue;
        }
        let spec_px = match c.spec_w {
            Len::Px(p) => Some(if c.content_box { p + c.inset_h } else { p }),
            _ => None,
        };
        if c.cs == 1 {
            cmin[c.c] = cmin[c.c].max(c.min_w);
            cmax[c.c] = cmax[c.c].max(c.max_w);
            if let Some(p) = spec_px {
                cfix[c.c] = cfix[c.c].max(p);
            }
            if let Len::Pct(p) = c.spec_w {
                cpct[c.c] = cpct[c.c].max(p);
                if c.content_box {
                    cins[c.c] = cins[c.c].max(c.inset_h);
                }
            }
        } else {
            spanning.push(i);
        }
    }
    for c in 0..n {
        if cfix[c] > 0.0 {
            cmax[c] = cmax[c].max(cfix[c]);
        }
    }
    for &i in &spanning {
        let c = &d.cells[i];
        let spec_px = match c.spec_w {
            Len::Px(p) => Some(if c.content_box { p + c.inset_h } else { p }),
            _ => None,
        };
        let range = c.c..(c.c + c.cs).min(n);
        let gaps = if d.collapse { 0.0 } else { d.sp.0 * (c.cs - 1) as f32 };
        for (need, arr, weights) in [(c.min_w - gaps, 0usize, true), (c.max_w.max(spec_px.unwrap_or(0.0)) - gaps, 1usize, true)] {
            let _ = weights;
            let cur: f32 = if arr == 0 { cmin[range.clone()].iter().sum() } else { cmax[range.clone()].iter().sum() };
            if need > cur {
                let extra = need - cur;
                let wsum: f32 = cmax[range.clone()].iter().sum();
                let cnt = range.len() as f32;
                for k in range.clone() {
                    let share = if wsum > 0.0 { cmax[k] / wsum } else { 1.0 / cnt };
                    if arr == 0 {
                        cmin[k] += extra * share;
                    } else {
                        cmax[k] += extra * share;
                    }
                }
            }
        }
    }
    for c in 0..n {
        cmax[c] = cmax[c].max(cmin[c]);
    }
    d.colmin = cmin;
    d.colmax = cmax;
    d.colpct = cpct;
    d.colfix = cfix;
    d.colinset = cins;
}

fn solve_cols(d: &Table, wt: f32) -> Vec<f32> {
    let n = d.ncols;
    if n == 0 {
        return vec![];
    }
    let a = (wt - d.chrome_w()).max(0.0);
    let mut w = vec![0.0f32; n];
    if d.fixed && d.w_specified {
        let mut used = 0.0;
        let mut autos = vec![];
        for c in 0..n {
            if d.colpct[c] > 0.0 {
                w[c] = d.colpct[c] / 100.0 * a + d.colinset[c];
                used += w[c];
            } else if d.colfix[c] > 0.0 {
                w[c] = d.colfix[c];
                used += w[c];
            } else {
                autos.push(c);
            }
        }
        if !autos.is_empty() {
            let share = ((a - used) / autos.len() as f32).max(0.0);
            for &c in &autos {
                w[c] = share;
            }
        } else if used < a && used > 0.0 {
            let k = a / used;
            for x in w.iter_mut() {
                *x *= k;
            }
        }
        return w;
    }
    let mut is_pct = vec![false; n];
    let mut used_pct = 0.0;
    for c in 0..n {
        if d.colpct[c] > 0.0 {
            is_pct[c] = true;
            w[c] = (d.colpct[c] / 100.0 * a).max(d.colmin[c]);
            used_pct += w[c];
        }
    }
    let autos: Vec<usize> = (0..n).filter(|&c| !is_pct[c]).collect();
    let rest = a - used_pct;
    let base: f32 = autos.iter().map(|&c| d.colmin[c]).sum();
    for &c in &autos {
        w[c] = d.colmin[c];
    }
    let extra = rest - base;
    if extra > 0.0 {
        let growth: f32 = autos.iter().map(|&c| d.colmax[c] - d.colmin[c]).sum();
        if autos.is_empty() {
            let tot: f32 = w.iter().sum();
            if tot > 0.0 {
                let k = (tot + extra) / tot;
                for x in w.iter_mut() {
                    *x *= k;
                }
            }
        } else if extra <= growth {
            for &c in &autos {
                let g = d.colmax[c] - d.colmin[c];
                w[c] = d.colmin[c] + if growth > 0.0 { extra * g / growth } else { 0.0 };
            }
        } else {
            for &c in &autos {
                w[c] = d.colmax[c];
            }
            let left = extra - growth;
            let flex: Vec<usize> = autos.iter().copied().filter(|&c| d.colfix[c] <= 0.0).collect();
            let pool = if flex.is_empty() { autos.clone() } else { flex };
            let wsum: f32 = pool.iter().map(|&c| d.colmax[c]).sum();
            for &c in &pool {
                w[c] += if wsum > 0.0 { left * d.colmax[c] / wsum } else { left / pool.len() as f32 };
            }
        }
    }
    w
}

fn max_total(d: &Table) -> f32 {
    let n = d.ncols;
    let sum_all: f32 = d.colmax.iter().sum();
    let pct_sum: f32 = d.colpct.iter().sum();
    let mut best = sum_all;
    if pct_sum > 0.0 && pct_sum < 100.0 {
        let non: f32 = (0..n).filter(|&c| d.colpct[c] <= 0.0).map(|c| d.colmax[c]).sum();
        best = best.max(non / (1.0 - pct_sum / 100.0));
    }
    for c in 0..n {
        if d.colpct[c] > 0.0 {
            best = best.max(d.colmax[c] * 100.0 / d.colpct[c]);
        }
    }
    best
}

fn geometry<R: Run + ?Sized>(r: &mut R, d: &mut Table, wt: f32) -> Rc<Geom> {
    let key = (wt * 64.0).round() as i64;
    if let Some((k, g)) = &d.cache {
        if *k == key {
            return g.clone();
        }
    }
    ensure_intrinsic(r, d);
    let colw = solve_cols(d, wt);
    let sp = if d.collapse { (0.0, 0.0) } else { d.sp };
    // captions
    let mut cap_h = vec![];
    let (mut cap_top, mut cap_bot) = (0.0f32, 0.0f32);
    for i in 0..d.caps.len() {
        let node = d.caps[i].node;
        set_cell_size(&mut d.tree, node, Some(wt), None);
        r.run(&mut d.tree, node, Size { width: AvailableSpace::Definite(wt), height: AvailableSpace::MaxContent });
        let h = node_size(&d.tree, node).1.max(d.caps[i].min_h);
        cap_h.push(h);
        if d.caps[i].bottom {
            cap_bot += h;
        } else {
            cap_top += h;
        }
    }
    // natural cell heights
    let nr = d.nrows;
    let mut rowh = d.row_h.clone();
    let mut row_base = vec![0.0f32; nr];
    let mut row_below = vec![0.0f32; nr];
    let mut nat: Vec<f32> = vec![0.0; d.cells.len()];
    for i in 0..d.cells.len() {
        let (c0, cs, node) = (d.cells[i].c, d.cells[i].cs, d.cells[i].node);
        let w: f32 = colw[c0..(c0 + cs).min(colw.len())].iter().sum::<f32>() + sp.0 * (cs - 1) as f32;
        d.cells[i].resize(&mut d.tree, Some(w), None);
        r.run(&mut d.tree, node, Size { width: AvailableSpace::Definite(w), height: AvailableSpace::MaxContent });
        let hn = node_size(&d.tree, node).1;
        let c = &d.cells[i];
        let spec = match c.spec_h {
            Len::Px(p) => (if c.content_box { p + c.inset_v } else { p }).max(0.0),
            _ => 0.0,
        };
        nat[i] = hn.max(spec);
        if c.valign == VAl::Baseline && c.rs == 1 {
            row_base[c.r] = row_base[c.r].max(c.base);
            row_below[c.r] = row_below[c.r].max(hn - c.base);
        }
    }
    for rr in 0..nr {
        if row_base[rr] > 0.0 {
            rowh[rr] = rowh[rr].max(row_base[rr] + row_below[rr]);
        }
    }
    for (i, c) in d.cells.iter().enumerate() {
        if c.rs == 1 {
            rowh[c.r] = rowh[c.r].max(nat[i]);
        }
    }
    for (i, c) in d.cells.iter().enumerate() {
        if c.rs > 1 {
            let end = (c.r + c.rs).min(nr);
            let cur: f32 = rowh[c.r..end].iter().sum::<f32>() + sp.1 * (c.rs - 1) as f32;
            if nat[i] > cur {
                let extra = (nat[i] - cur) / (end - c.r) as f32;
                for k in c.r..end {
                    rowh[k] += extra;
                }
            }
        }
    }
    let nat_h = cap_top + cap_bot + d.inset[0] + d.inset[2] + rowh.iter().sum::<f32>() + d.gaps_v();
    let g = Rc::new(Geom { colw, rowh, nat_h, cap_top, cap_bot, cap_h, row_base });
    d.cache = Some((key, g.clone()));
    g
}

/// Size of a table leaf for the outer layout (see `Run` for the layout driver).
pub fn measure<R: Run + ?Sized>(r: &mut R, idx: usize, known: Size<Option<f32>>, av: Size<AvailableSpace>) -> Size<f32> {
    let Some(mut d) = REG.with(|m| m.borrow_mut().remove(&idx)) else { return Size::ZERO };
    ensure_intrinsic(r, &mut d);
    let chrome = d.chrome_w();
    let min_total = d.colmin.iter().sum::<f32>() + chrome;
    let max_t = max_total(&d) + chrome;
    let wt = match known.width {
        Some(w) => w.max(min_total),
        None => match av.width {
            AvailableSpace::MinContent => min_total,
            AvailableSpace::MaxContent => max_t,
            AvailableSpace::Definite(a) => {
                if max_t <= a {
                    max_t
                } else {
                    a.max(min_total)
                }
            }
        },
    };
    let g = geometry(r, &mut d, wt);
    let h = known.height.map(|h| h.max(g.nat_h)).unwrap_or(g.nat_h);
    REG.with(|m| m.borrow_mut().insert(idx, d));
    Size { width: wt, height: h }
}

// ---------------------------------------------------------------------------------------------
// Finalizing: write positions
// ---------------------------------------------------------------------------------------------

pub fn finalize<R: Run + ?Sized>(r: &mut R, idx: usize) {
    let Some(mut d) = REG.with(|m| m.borrow_mut().remove(&idx)) else { return };
    let (fw, fh) = {
        let b = r.lbox(idx);
        (b.w, b.h)
    };
    ensure_intrinsic(r, &mut d);
    let wt = fw.max(d.colmin.iter().sum::<f32>() + d.chrome_w());
    let g = geometry(r, &mut d, wt);
    let sp = if d.collapse { (0.0, 0.0) } else { d.sp };
    let nr = d.nrows;
    // distribute extra height proportionally to the rows
    let mut rowh = g.rowh.clone();
    let extra = fh - g.nat_h;
    if extra > 0.5 && nr > 0 {
        let mut auto_row = vec![true; nr];
        for (r, v) in d.row_h.iter().enumerate() {
            if *v > 0.0 {
                auto_row[r] = false;
            }
        }
        for c in &d.cells {
            if c.rs == 1 && matches!(c.spec_h, Len::Px(_)) {
                auto_row[c.r] = false;
            }
        }
        if !auto_row.iter().any(|a| *a) {
            auto_row = vec![true; nr];
        }
        let tot: f32 = (0..nr).filter(|&r| auto_row[r]).map(|r| rowh[r]).sum();
        let cnt = auto_row.iter().filter(|a| **a).count() as f32;
        for r in 0..nr {
            if auto_row[r] {
                rowh[r] += if tot > 0.0 { extra * rowh[r] / tot } else { extra / cnt };
            }
        }
    }
    let colw = g.colw.clone();
    let mut colx = vec![0.0f32; colw.len()];
    let mut x = d.inset[3] + sp.0;
    for (i, w) in colw.iter().enumerate() {
        colx[i] = x;
        x += w + sp.0;
    }
    let mut rowy = vec![0.0f32; nr];
    let mut y = g.cap_top + d.inset[0] + sp.1;
    for (i, h) in rowh.iter().enumerate() {
        rowy[i] = y;
        y += h + sp.1;
    }
    // lay out every cell at its final size
    for i in 0..d.cells.len() {
        let (c0, cs, r0, rs, node, valign) = (d.cells[i].c, d.cells[i].cs, d.cells[i].r, d.cells[i].rs, d.cells[i].node, d.cells[i].valign);
        let w: f32 = colw[c0..(c0 + cs).min(colw.len())].iter().sum::<f32>() + sp.0 * (cs - 1) as f32;
        let end = (r0 + rs).min(nr);
        let h: f32 = rowh[r0..end].iter().sum::<f32>() + sp.1 * (rs - 1) as f32;
        d.cells[i].resize(&mut d.tree, Some(w), Some(h));
        if let Ok(st) = d.tree.style(node) {
            let mut st = st.clone();
            match valign {
                VAl::Middle | VAl::Bottom => {
                    st.display = taffy::Display::Flex;
                    st.flex_direction = taffy::FlexDirection::Column;
                    st.justify_content = if valign == VAl::Middle { taffy::JustifyContent::CENTER } else { taffy::JustifyContent::FLEX_END };
                }
                VAl::Baseline => {
                    let off = (g.row_base[r0] - d.cells[i].base).max(0.0);
                    if rs == 1 && off > 0.0 {
                        st.padding.top = taffy::LengthPercentage::length(d.cells[i].pad_top + off);
                    }
                }
                VAl::Top => {}
            }
            let _ = d.tree.set_style(node, st);
        }
        r.run(&mut d.tree, node, Size { width: AvailableSpace::Definite(w), height: AvailableSpace::Definite(h) });
    }
    for i in 0..d.caps.len() {
        let node = d.caps[i].node;
        set_cell_size(&mut d.tree, node, Some(wt), Some(g.cap_h[i]));
        r.run(&mut d.tree, node, Size { width: AvailableSpace::Definite(wt), height: AvailableSpace::Definite(g.cap_h[i]) });
    }
    let members = d.members.clone();
    r.read(&d.tree, &members);
    // positions (override what `read` took from the tree)
    let t_h = fh - g.cap_top - g.cap_bot;
    {
        let tb = r.lbox(d.t_box);
        tb.x = 0.0;
        tb.y = g.cap_top;
        tb.w = wt;
        tb.h = t_h.max(0.0);
        tb.border = [d.inset[0] - px_of_pad(&tb.style, 0), d.inset[1] - px_of_pad(&tb.style, 1), d.inset[2] - px_of_pad(&tb.style, 2), d.inset[3] - px_of_pad(&tb.style, 3)];
        tb.padding = [px_of_pad(&tb.style, 0), px_of_pad(&tb.style, 1), px_of_pad(&tb.style, 2), px_of_pad(&tb.style, 3)];
    }
    for i in 0..d.cells.len() {
        let c = &d.cells[i];
        let end = (c.r + c.rs).min(nr);
        let w: f32 = colw[c.c..(c.c + c.cs).min(colw.len())].iter().sum::<f32>() + sp.0 * (c.cs - 1) as f32;
        let h: f32 = rowh[c.r..end].iter().sum::<f32>() + sp.1 * (c.rs - 1) as f32;
        let (cx, cy) = (colx[c.c], rowy[c.r] - g.cap_top);
        let bx = r.lbox(c.bx);
        bx.x = cx;
        bx.y = cy;
        bx.w = w;
        bx.h = h;
        for &p in &c.proxies {
            let pb = r.lbox(p);
            pb.x = cx;
            pb.y = cy;
            pb.w = w;
            pb.h = h;
            pb.border = [0.0; 4];
            pb.padding = [0.0; 4];
        }
    }
    let (mut top_y, mut bot_y) = (0.0f32, fh - g.cap_bot);
    for i in 0..d.caps.len() {
        let hh = g.cap_h[i];
        let bx = r.lbox(d.caps[i].bx);
        bx.x = 0.0;
        bx.w = wt;
        bx.h = hh;
        if d.caps[i].bottom {
            bx.y = bot_y;
            bot_y += hh;
        } else {
            bx.y = top_y;
            top_y += hh;
        }
    }
    let nested = d.nested;
    let _ = nested;
    REG.with(|m| m.borrow_mut().insert(idx, d));
    // nested tables: their leaves just got their final size
    let inner: Vec<usize> = REG.with(|m| {
        let m = m.borrow();
        m.get(&idx).map(|t| t.members.iter().copied().filter(|i| m.contains_key(i)).collect()).unwrap_or_default()
    });
    for i in inner {
        finalize(r, i);
    }
}

fn px_of_pad(s: &Style, k: usize) -> f32 {
    px_of(s.padding[k])
}

/// Default layout mode: finalizes every top-level table after the main layout has been read.
pub fn finalize_default(boxes: &mut Vec<LBox>, eng: &mut TextEngine) {
    let mut ids: Vec<usize> = REG.with(|m| m.borrow().iter().filter(|(_, t)| !t.nested).map(|(i, _)| *i).collect());
    ids.sort_unstable();
    let mut r = DefRun { boxes, eng };
    for i in ids {
        finalize(&mut r, i);
    }
}

// ---------------------------------------------------------------------------------------------
// Default layout mode glue
// ---------------------------------------------------------------------------------------------

pub struct DefRun<'a> {
    pub boxes: &'a mut Vec<LBox>,
    pub eng: &'a mut TextEngine,
}

impl Run for DefRun<'_> {
    fn run(&mut self, tree: &mut TaffyTree<usize>, node: TNode, avail: Size<AvailableSpace>) {
        tree.compute_layout_with_measure(node, avail, |inputs, _n, ctx, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, av| match ctx {
                    Some(i) => measure_def(&mut *self.boxes, &mut *self.eng, *i, known, av),
                    None => Size::ZERO,
                },
            )
        })
        .expect("layout");
    }
    fn read(&mut self, tree: &TaffyTree<usize>, members: &[usize]) {
        for &i in members {
            let Ok(l) = tree.layout(self.boxes[i].node) else { continue };
            let l = *l;
            let bx = &mut self.boxes[i];
            bx.exact_w = tree.unrounded_layout(bx.node).size.width;
            bx.x = l.location.x;
            bx.y = l.location.y;
            bx.w = l.size.width;
            bx.h = l.size.height;
            bx.border = [l.border.top, l.border.right, l.border.bottom, l.border.left];
            bx.padding = [l.padding.top, l.padding.right, l.padding.bottom, l.padding.left];
        }
    }
    fn lbox(&mut self, i: usize) -> &mut LBox {
        &mut self.boxes[i]
    }
}

/// Measure callback of the default layout (tables, or any other leaf).
pub fn measure_def(boxes: &mut Vec<LBox>, eng: &mut TextEngine, i: usize, known: Size<Option<f32>>, av: Size<AvailableSpace>) -> Size<f32> {
    if is_table(i) {
        return measure(&mut DefRun { boxes, eng }, i, known, av);
    }
    measure_box(&mut boxes[i], eng, known, av)
}

impl<'a> Host for Builder<'a> {
    fn begin(&mut self) -> (TaffyTree<usize>, usize) {
        self.begin_own(false)
    }
    fn end(&mut self, token: (TaffyTree<usize>, usize)) -> (TaffyTree<usize>, Vec<usize>) {
        self.end_own(token)
    }
    fn mk(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str) -> usize {
        self.make_box(style, kind, children, tag, None)
    }
    fn content(&mut self, style: &Rc<Style>, kids: &[NodeId]) -> Vec<usize> {
        if self.inline_only(kids) {
            self.inline_content(style, kids)
        } else {
            self.build_children(style, kids, false)
        }
    }
    fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style)) {
        let node = self.boxes[idx].node;
        if let Ok(st) = self.tree.style(node) {
            let mut st = st.clone();
            f(&mut st);
            let _ = self.tree.set_style(node, st);
        }
    }
    fn skipped(&self, id: NodeId) -> bool {
        Builder::skipped(self, id)
    }
    fn bx(&mut self, i: usize) -> &mut LBox {
        &mut self.boxes[i]
    }
    fn std(&self) -> bool {
        false
    }
    fn parent_is_flex(&self, id: NodeId) -> bool {
        let Some(p) = self.dom.nodes[id].parent else { return false };
        self.styles[p].as_ref().is_some_and(|s| s.display == Display::Flex || s.display == Display::Grid || (s.display == Display::Auto && s.flex_props_set))
    }
}

/// Hook for `Builder::build_element`: builds table-typed elements.
pub(super) fn build_default(b: &mut Builder, id: NodeId) -> Option<usize> {
    if !b.styles[id].as_ref().is_some_and(|s| s.tbl.is_some()) {
        return None;
    }
    let (dom, styles) = (b.dom, b.styles);
    build(b, dom, styles, id)
}

/// HTML optional end tags for table content (called by the parser before a start tag is pushed).
pub fn implied_end_tags(dom: &Dom, stack: &mut Vec<NodeId>, tag: &str) {
    let (set, stop): (&[&str], &[&str]) = match tag {
        "td" | "th" => (&["td", "th"], &["tr", "table"]),
        "tr" => (&["td", "th", "tr"], &["table", "tbody", "thead", "tfoot"]),
        "thead" | "tbody" | "tfoot" => (&["td", "th", "tr", "thead", "tbody", "tfoot"], &["table"]),
        _ => return,
    };
    let mut cut = None;
    for pos in (1..stack.len()).rev() {
        let t = dom.tag(stack[pos]).unwrap_or("");
        if stop.contains(&t) {
            break;
        }
        if set.contains(&t) {
            cut = Some(pos);
        }
    }
    if let Some(p) = cut {
        stack.truncate(p);
    }
}
