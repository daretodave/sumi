//! Standards mode (`Options.standards`): browser block + inline formatting on top of Taffy.
//!
//! Block containers use Taffy's block layout. Inline content of a block is one "inline formatting context"
//! (IFC): a Taffy leaf whose measure function runs our own line breaker (`inline.rs`). After layout every IFC
//! is turned into synthetic child boxes (text fragments, inline-box backgrounds, atomic inlines) so the
//! regular painter draws them. Atomic inlines (inline-block, images, inline-flex...) live in detached Taffy trees.
// flow: this module is a child of `layout` (see the `#[path]` declarations there) so it can reuse its private items.

use super::inline::*;
use super::{apply_transform, measure_box, process_whitespace, BoxKind, BuildOptions, Builder, LBox, WsState, SKIP_TAGS};
use crate::css::{Declaration, Len, LenCtx, Rgba};
use crate::html::{Dom, Node, NodeId, NodeKind};
use crate::style::*;
use crate::text::{Run, RunStyle, TextBlock, TextEngine, WrapMode};
use cosmic_text::{fontdb, Attrs, Buffer, Family, Metrics, Shaping, Style as FontStyle, Weight, Wrap};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use taffy::{AvailableSpace, NodeId as TNode, Size, TaffyTree};
#[cfg(feature = "float")]
#[path = "floatlay.rs"]
mod floatlay; // float:
#[cfg(feature = "table")]
#[path = "table_std.rs"]
mod table_std; // table: standards-mode glue for tables

// ---------------------------------------------------------------------------------------------
// Mode flag + side table of standards-only properties
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SD {
    None,
    Inline,
    Block,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    ListItem,
    FlowRoot,
    Contents,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum VA {
    Baseline,
    Sub,
    Super,
    Top,
    Bottom,
    TextTop,
    TextBottom,
    Middle,
    Len(f32),
    Pct(f32),
}

#[derive(Clone, Debug)]
pub struct Side {
    pub disp: SD,
    pub va: VA,
    pub list: String,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static SIDE: RefCell<HashMap<NodeId, Side>> = RefCell::new(HashMap::new());
    static UA: Rc<crate::css::Stylesheet> = Rc::new(crate::css::parse_stylesheet(include_str!("ua.css")));
}

pub fn on() -> bool {
    ON.with(|c| c.get())
}

pub fn set_on(v: bool) {
    ON.with(|c| c.set(v));
    SIDE.with(|s| s.borrow_mut().clear());
}

#[cfg(feature = "text-extra")]
pub fn is_list_item(id: NodeId) -> bool {
    side(id).disp == SD::ListItem
}

fn side(id: NodeId) -> Side {
    SIDE.with(|s| s.borrow().get(&id).cloned()).unwrap_or(Side { disp: SD::Inline, va: VA::Baseline, list: "disc".into() })
}

/// UA declarations (in sheet order) matching an element.
pub fn ua_decls(dom: &Dom, id: NodeId) -> Vec<Declaration> {
    let sheet = UA.with(|u| u.clone());
    let mut out = vec![];
    for r in &sheet.rules {
        if crate::css::selector_matches(&r.selector, dom, id) {
            out.extend(r.decls.iter().cloned());
        }
    }
    out
}

/// Records display / vertical-align / list-style for an element from its resolved declarations.
pub fn record(id: NodeId, parent: Option<NodeId>, resolved: &[(String, String)], lctx: &LenCtx) {
    let inherited = parent.map(|p| side(p).list).unwrap_or_else(|| "disc".into());
    let mut s = Side { disp: SD::Inline, va: VA::Baseline, list: inherited };
    for (n, v) in resolved {
        let lv = v.trim().to_ascii_lowercase();
        match n.as_str() {
            "display" => {
                s.disp = match lv.as_str() {
                    "none" => SD::None,
                    "block" => SD::Block,
                    "inline-block" => SD::InlineBlock,
                    "flex" => SD::Flex,
                    "inline-flex" => SD::InlineFlex,
                    "grid" => SD::Grid,
                    "inline-grid" => SD::InlineGrid,
                    "list-item" => SD::ListItem,
                    "flow-root" => SD::FlowRoot,
                    "contents" => SD::Contents,
                    "inline" => SD::Inline,
                    "table" | "-webkit-box" => SD::Block,
                    _ => s.disp,
                }
            }
            "vertical-align" => {
                s.va = match lv.as_str() {
                    "baseline" => VA::Baseline,
                    "sub" => VA::Sub,
                    "super" => VA::Super,
                    "top" => VA::Top,
                    "bottom" => VA::Bottom,
                    "text-top" => VA::TextTop,
                    "text-bottom" => VA::TextBottom,
                    "middle" => VA::Middle,
                    _ => match crate::css::parse_len(&lv, lctx) {
                        Some(Len::Px(p)) => VA::Len(p),
                        Some(Len::Pct(p)) => VA::Pct(p),
                        _ => s.va,
                    },
                }
            }
            "list-style-type" | "list-style" => {
                if let Some(t) = lv.split_whitespace().find(|t| ["disc", "circle", "square", "decimal", "none", "lower-alpha", "upper-alpha", "lower-roman", "upper-roman"].contains(t)) {
                    s.list = t.to_string();
                }
            }
            _ => {}
        }
    }
    SIDE.with(|m| m.borrow_mut().insert(id, s));
}

/// Wraps the parsed document in html/body like a browser does (so body margins and UA rules apply).
pub fn normalize_dom(dom: &mut Dom) {
    fn new_el(dom: &mut Dom, tag: &str, parent: NodeId) -> NodeId {
        dom.nodes.push(Node { kind: NodeKind::Element { tag: tag.to_string(), attrs: HashMap::new() }, parent: Some(parent), children: vec![] });
        dom.nodes.len() - 1
    }
    let top = dom.nodes[0].children.clone();
    let html = match top.iter().copied().find(|&i| dom.tag(i) == Some("html")) {
        Some(h) => h,
        None => {
            let h = new_el(dom, "html", 0);
            for &c in &top {
                dom.nodes[c].parent = Some(h);
            }
            dom.nodes[h].children = top;
            dom.nodes[0].children = vec![h];
            h
        }
    };
    let kids = dom.nodes[html].children.clone();
    if !kids.iter().any(|&i| dom.tag(i) == Some("body")) {
        let b = new_el(dom, "body", html);
        let (heads, rest): (Vec<NodeId>, Vec<NodeId>) = kids.iter().partition(|&&i| dom.tag(i) == Some("head"));
        for &c in &rest {
            dom.nodes[c].parent = Some(b);
        }
        dom.nodes[b].children = rest;
        let mut nk = heads;
        nk.push(b);
        dom.nodes[html].children = nk;
    }
}

// ---------------------------------------------------------------------------------------------
// Font metrics + shaping
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
struct Mt {
    asc: f32,
    desc: f32,
    lh: f32,
    size: f32,
    top_ext: f32,
    bot_ext: f32,
}

fn metrics_of(eng: &mut TextEngine, s: &Style) -> Mt {
    let family = eng.resolve_family(&s.font_family);
    let q = fontdb::Query {
        families: &[Family::Name(&family)],
        weight: Weight(s.font_weight),
        style: if s.italic { FontStyle::Italic } else { FontStyle::Normal },
        ..Default::default()
    };
    let (a, d, g) = eng
        .fs
        .db()
        .query(&q)
        .and_then(|id| eng.fs.get_font(id, Weight(s.font_weight)))
        .map(|f| {
            let m = f.as_swash().metrics(&[]);
            let u = (m.units_per_em as f32).max(1.0);
            (m.ascent / u, m.descent / u, m.leading / u)
        })
        .unwrap_or((0.97, 0.24, 0.0));
    let size = s.font_size;
    let (asc, desc) = ((a * size).round(), (d * size).round());
    let lh = match s.line_height {
        LineHeight::Normal => asc + desc + (g * size).round(),
        LineHeight::Num(n) => size * n,
        LineHeight::Px(p) => p,
    };
    let top_ext = asc + ((lh - (asc + desc)) / 2.0).floor();
    Mt { asc, desc, lh, size, top_ext, bot_ext: lh - top_ext }
}

/// x offset of every byte index of `text` when shaped on one line.
fn shape_pos(eng: &mut TextEngine, text: &str, run: &RunStyle) -> Vec<f32> {
    let t: String = text.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    let mut buf = Buffer::new_empty(Metrics::new(run.size.max(1.0), run.line_height.max(1.0)));
    buf.set_wrap(Wrap::None);
    let mut a = Attrs::new()
        .family(Family::Name(&run.family))
        .weight(Weight(run.weight))
        .style(if run.italic { FontStyle::Italic } else { FontStyle::Normal })
        .metrics(Metrics::new(run.size.max(1.0), run.line_height.max(1.0)));
    if run.letter_spacing != 0.0 {
        a = a.letter_spacing(run.letter_spacing / run.size.max(1.0));
    }
    buf.set_rich_text([(t.as_str(), a)], &Attrs::new(), Shaping::Advanced, None);
    buf.set_size(None, None);
    buf.shape_until_scroll(&mut eng.fs, false);
    let mut pos = vec![0.0f32; text.len() + 1];
    for r in buf.layout_runs() {
        for g in r.glyphs {
            let Some(seg) = t.get(g.start..g.end) else { continue };
            let n = seg.chars().count().max(1) as f32;
            for (k, (bi, _)) in seg.char_indices().enumerate() {
                pos[g.start + bi] = g.x + g.w * k as f32 / n;
            }
            pos[g.end] = g.x + g.w;
        }
    }
    for i in 1..pos.len() {
        if pos[i] < pos[i - 1] {
            pos[i] = pos[i - 1];
        }
    }
    pos
}

// ---------------------------------------------------------------------------------------------
// IFC data
// ---------------------------------------------------------------------------------------------

struct TextItem {
    text: String,
    run: RunStyle,
    style: Rc<Style>,
    pos: Vec<f32>,
}

struct IBox {
    style: Rc<Style>,
    ml: f32,
    mr: f32,
    bl: f32,
    br: f32,
    pl: f32,
    pr: f32,
    pt: f32,
    pb: f32,
    bt: f32,
    bb: f32,
    mt: Mt,
    shift: f32,
    /// 0 baseline, 1 line-top, 2 line-bottom
    mode: u8,
}

impl IBox {
    fn left(&self) -> f32 {
        self.ml + self.bl + self.pl
    }
    fn right(&self) -> f32 {
        self.mr + self.br + self.pr
    }
}

struct IfcData {
    items: Vec<TextItem>,
    atoms: Vec<Atom>,
    boxes: Vec<IBox>,
    /// (root box idx, vertical-align)
    atomics: Vec<(usize, VA)>,
    strut: Mt,
    align: TextAlign,
    #[cfg(feature = "text-extra")]
    tx2: Option<Rc<crate::textx::Tx2>>, // text-extra:
    cache: Option<(Option<i64>, Rc<Lay>)>,
}

#[derive(Clone, Debug)]
enum Piece {
    Text { item: usize, s: usize, e: usize, x: f32, base: f32, owner: Option<usize> },
    Frag { bx: usize, x0: f32, x1: f32, base: f32, first: bool, last: bool },
    Atomic { k: usize, x: f32, y: f32 },
}

#[derive(Debug, Default)]
struct Lay {
    pieces: Vec<Piece>,
    width: f32,
    height: f32,
    first_base: Option<f32>,
    last_base: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct AR {
    w: f32,
    h: f32,
    base: f32,
    ml: f32,
    mr: f32,
    mt: f32,
    mb: f32,
}

struct Detached {
    tree: TaffyTree<usize>,
    node: TNode,
    members: Vec<usize>,
    orig: taffy::Style,
}

struct Cx<'a, 'b> {
    b: &'a mut Builder<'b>,
    ifc: HashMap<usize, IfcData>,
    detached: HashMap<usize, Detached>,
    laid: HashMap<usize, (Option<i64>, AR)>,
    #[cfg(feature = "float")]
    flt: HashMap<usize, (f32, Vec<crate::float::Excl>)>, // float: exclusions per IFC
    #[cfg(feature = "float")]
    has_floats: bool, // float:
}

// ---------------------------------------------------------------------------------------------
// Vertical alignment
// ---------------------------------------------------------------------------------------------

/// (baseline shift up, mode) of a box relative to its parent's baseline.
fn va_delta(va: VA, own: &Mt, parent: &Mt) -> (f32, u8) {
    match va {
        VA::Baseline => (0.0, 0),
        VA::Sub => (-(parent.size / 5.0 + 1.0), 0),
        VA::Super => (parent.size / 3.0 + 1.0, 0),
        VA::Len(l) => (l, 0),
        VA::Pct(p) => (own.lh * p / 100.0, 0),
        VA::Middle => (parent.size * 0.5 / 2.0 - (own.top_ext - own.bot_ext) / 2.0, 0),
        VA::TextTop => (parent.asc - own.top_ext, 0),
        VA::TextBottom => (own.bot_ext - parent.desc, 0),
        VA::Top => (0.0, 1),
        VA::Bottom => (0.0, 2),
    }
}

// ---------------------------------------------------------------------------------------------
// Building the box tree
// ---------------------------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum Cls {
    Skip,
    Abs,
    Inline,
    Block,
}

struct Sd<'a> {
    b: Builder<'a>,
    members: Vec<Vec<usize>>,
    ifc: HashMap<usize, IfcData>,
    detached: HashMap<usize, Detached>,
    lis: Vec<(usize, NodeId)>,
    #[cfg(feature = "float")]
    fl: bool, // float: the document uses float
}

struct Col {
    items: Vec<TextItem>,
    atoms: Vec<Atom>,
    boxes: Vec<IBox>,
    atomics: Vec<(usize, VA)>,
    ws: WsState,
}

fn px(l: Len) -> f32 {
    match l {
        Len::Px(p) => p,
        _ => 0.0,
    }
}

impl<'a> Sd<'a> {
    fn mk(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str, ratio: Option<f32>) -> usize {
        let i = self.b.make_box(style, kind, children, tag, ratio);
        self.members.last_mut().expect("members").push(i);
        i
    }

    fn patch(&mut self, idx: usize, f: impl FnOnce(&mut taffy::Style)) {
        let node = self.b.boxes[idx].node;
        if let Ok(st) = self.b.tree.style(node) {
            let mut st = st.clone();
            f(&mut st);
            let _ = self.b.tree.set_style(node, st);
        }
    }

    fn flatten(&self, ids: &[NodeId]) -> Vec<NodeId> {
        let mut out = vec![];
        for &i in ids {
            if matches!(self.b.dom.nodes[i].kind, NodeKind::Element { .. }) && side(i).disp == SD::Contents && !self.skipped(i) {
                let kids = self.b.dom.nodes[i].children.clone();
                out.extend(self.flatten(&kids));
            } else {
                out.push(i);
            }
        }
        out
    }

    fn skipped(&self, id: NodeId) -> bool {
        match self.b.dom.tag(id) {
            Some(t) => SKIP_TAGS.contains(&t) || side(id).disp == SD::None || self.b.styles[id].is_none(),
            None => false,
        }
    }

    fn has_block_desc(&self, id: NodeId) -> bool {
        self.b.dom.nodes[id].children.iter().any(|&c| match &self.b.dom.nodes[c].kind {
            NodeKind::Element { .. } => match self.cls(c) {
                Cls::Block => true,
                Cls::Inline => side(c).disp == SD::Inline && self.b.dom.tag(c) != Some("img") && self.has_block_desc(c),
                _ => false,
            },
            _ => false,
        })
    }

    fn cls(&self, id: NodeId) -> Cls {
        if self.skipped(id) {
            return Cls::Skip;
        }
        let Some(st) = self.b.styles[id].as_ref() else { return Cls::Skip };
        if st.position == Position::Absolute {
            return Cls::Abs;
        }
        #[cfg(feature = "float")]
        if crate::float::is_floated(st) {
            return Cls::Block; // float: floats are blockified
        }
        #[cfg(feature = "table")]
        match table_std::cls(st) {
            1 => return Cls::Inline, // table: inline-table
            2 => return Cls::Block,  // table: table and table parts
            _ => {}
        }
        let tag = self.b.dom.tag(id).unwrap_or("");
        match side(id).disp {
            SD::Block | SD::Flex | SD::Grid | SD::ListItem | SD::FlowRoot => Cls::Block,
            SD::Inline => {
                if tag != "br" && tag != "img" && tag != "svg" && self.has_block_desc(id) {
                    Cls::Block
                } else {
                    Cls::Inline
                }
            }
            SD::InlineBlock | SD::InlineFlex | SD::InlineGrid => Cls::Inline,
            SD::None | SD::Contents => Cls::Skip,
        }
    }

    fn block_children(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Vec<usize> {
        let ids = self.flatten(ids);
        let mut out = vec![];
        let mut pending: Vec<NodeId> = vec![];
        for id in ids {
            match &self.b.dom.nodes[id].kind {
                NodeKind::Text(_) => pending.push(id),
                NodeKind::Element { .. } => match self.cls(id) {
                    Cls::Skip => {}
                    Cls::Abs => {
                        if let Some(c) = self.element(id, false) {
                            out.push(c);
                        }
                    }
                    Cls::Inline => pending.push(id),
                    Cls::Block => {
                        self.flush(parent, &mut pending, &mut out);
                        if let Some(c) = self.element(id, false) {
                            out.push(c);
                        }
                    }
                },
                _ => {}
            }
        }
        self.flush(parent, &mut pending, &mut out);
        out
    }

    fn flex_children(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Vec<usize> {
        let ids = self.flatten(ids);
        let mut out = vec![];
        for id in ids {
            match &self.b.dom.nodes[id].kind {
                NodeKind::Text(t) => {
                    if !t.chars().all(|c| c.is_ascii_whitespace()) {
                        if let Some(c) = self.make_ifc(parent, &[id]) {
                            out.push(c);
                        }
                    }
                }
                NodeKind::Element { .. } => {
                    if self.cls(id) != Cls::Skip {
                        if let Some(c) = self.element(id, true) {
                            out.push(c);
                        }
                    }
                }
                _ => {}
            }
        }
        out.sort_by_key(|&b| self.b.boxes[b].style.order);
        out
    }

    fn flush(&mut self, parent: &Rc<Style>, pending: &mut Vec<NodeId>, out: &mut Vec<usize>) {
        if pending.is_empty() {
            return;
        }
        let ids = std::mem::take(pending);
        if let Some(c) = self.make_ifc(parent, &ids) {
            #[cfg(feature = "float")]
            if self.fl {
                self.patch(c, |t| t.display = taffy::Display::Block); // float: IFC is an in-flow block so floats can sit beside it
            }
            out.push(c);
        }
    }

    fn element(&mut self, id: NodeId, _blockified: bool) -> Option<usize> {
        #[cfg(feature = "table")]
        if let Some(i) = table_std::element(self, id) {
            return Some(i); // table:
        }
        let tag = self.b.dom.tag(id)?.to_string();
        let style = self.b.styles[id].clone()?;
        if tag == "img" || tag == "svg" {
            let i = self.b.build_element(id)?;
            self.members.last_mut().expect("members").push(i);
            return Some(i);
        }
        let sd = side(id).disp;
        let kids = self.b.dom.nodes[id].children.clone();
        match sd {
            SD::Flex | SD::InlineFlex | SD::Grid | SD::InlineGrid => {
                let ch = self.flex_children(&style, &kids);
                let i = self.mk(style, BoxKind::Container, ch, &tag, None);
                #[cfg(feature = "float")]
                let keep_margin = crate::float::is_floated(&self.b.boxes[i].style); // float:
                #[cfg(not(feature = "float"))]
                let keep_margin = false;
                if matches!(sd, SD::InlineFlex | SD::InlineGrid) && !keep_margin {
                    self.patch(i, |t| t.margin = taffy::Rect::zero());
                }
                Some(i)
            }
            _ => {
                let ch = self.block_children(&style, &kids);
                #[cfg(feature = "multicol")]
                let mc = crate::multicol::is_container(&style) && self.members.len() == 1;
                #[cfg(feature = "multicol")]
                let ch = if mc { self.mc_wrap(&style, ch) } else { ch }; // multicol:
                let i = self.mk(style, BoxKind::Container, ch, &tag, None);
                #[cfg(feature = "multicol")]
                if mc {
                    crate::multicol::bind(i);
                }
                let bfc = matches!(sd, SD::FlowRoot | SD::InlineBlock);
                self.patch(i, |t| {
                    t.display = taffy::Display::Block;
                    if bfc {
                        t.overflow = taffy::Point { x: taffy::Overflow::Hidden, y: taffy::Overflow::Hidden };
                        t.scrollbar_width = 0.0;
                    }
                });
                if sd == SD::ListItem {
                    self.lis.push((i, id));
                }
                Some(i)
            }
        }
    }

    /// multicol: wraps the children of a column container into flow boxes (block display).
    #[cfg(feature = "multicol")]
    fn mc_wrap(&mut self, style: &Rc<Style>, ch: Vec<usize>) -> Vec<usize> {
        let kinds: Vec<_> = ch.iter().map(|&c| crate::multicol::kind_of(&self.b.boxes[c].style)).collect();
        let (kids, created) = crate::multicol::wrap(style, ch, &kinds, &mut |st, k, t| self.mk(st, BoxKind::Container, k, t, None));
        for c in created {
            self.patch(c, |t| t.display = taffy::Display::Block);
        }
        kids
    }

    // ---- inline formatting context ----

    fn make_ifc(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Option<usize> {
        let mut col = Col { items: vec![], atoms: vec![], boxes: vec![], atomics: vec![], ws: WsState { prev_space: true } };
        #[cfg(feature = "text-extra")]
        if let Some(m) = parent.tx2.as_deref().and_then(|t| t.marker.clone()).filter(|m| m.inside && m.kind != "none") {
            // text-extra: list-style-position: inside, the marker is an inline run before the content
            let s = crate::textx::label(&m.kind, m.n).unwrap_or_else(|| crate::textx::shape_glyph(&m.kind).to_string());
            let run = self.b.run_style(parent, false);
            let pos = shape_pos(self.b.eng, &s, &run);
            col.items.push(TextItem { text: s.clone(), run, style: parent.clone(), pos: pos.clone() });
            let item = col.items.len() - 1;
            for tk in tokenize(&s, true, false, false, false) {
                if tk.e > tk.s || tk.sp_e > tk.sp_s {
                    col.atoms.push(Atom { kind: AtomKind::Text { item, s: tk.s, e: tk.e, sp_e: tk.sp_e }, w: pos[tk.e] - pos[tk.s], sp: pos[tk.sp_e] - pos[tk.sp_s], brk: false, owner: None });
                }
            }
            col.ws.prev_space = true;
        }
        self.collect(ids, None, parent, &mut col);
        if col.atoms.is_empty() {
            return None;
        }
        // Whitespace-only content produces no line box.
        let any = col.atoms.iter().any(|a| match a.kind {
            AtomKind::Text { item, s, e, .. } => !col.items[item].text[s..e].is_empty(),
            AtomKind::Start(_) | AtomKind::End(_) => false,
            _ => true,
        });
        if !any {
            return None;
        }
        let style = Rc::new(Style::inherit_from(parent));
        let strut = metrics_of(self.b.eng, parent);
        let block = TextBlock::new(vec![], parent.text_align, WrapMode::None, None, false, parent.font_size, strut.lh);
        let idx = self.mk(style, BoxKind::Text(block), vec![], "#ifc", None);
        self.ifc.insert(idx, IfcData { items: col.items, atoms: col.atoms, boxes: col.boxes, atomics: col.atomics, strut, align: parent.text_align, cache: None, #[cfg(feature = "text-extra")] tx2: parent.tx2.clone() });
        Some(idx)
    }

    fn collect(&mut self, ids: &[NodeId], owner: Option<usize>, ost: &Rc<Style>, col: &mut Col) {
        for id in self.flatten(ids) {
            match self.b.dom.nodes[id].kind.clone() {
                NodeKind::Text(t) => {
                    let mut s = process_whitespace(&t, ost.white_space, &mut col.ws);
                    s = apply_transform(&s, ost.text_transform);
                    #[cfg(feature = "text-extra")]
                    if !ost.white_space.collapses_spaces() {
                        s = crate::textx::expand_tabs(&s, ost.tx2.as_deref().map_or(8.0, |t| t.tab)); // text-extra: tab-size
                    }
                    if s.is_empty() {
                        continue;
                    }
                    let run = self.b.run_style(ost, false);
                    let pos = shape_pos(self.b.eng, &s, &run);
                    let item = col.items.len();
                    let wsm = ost.white_space;
                    let toks = tokenize(&s, wsm.collapses_spaces(), wsm.wraps(), wsm.keeps_newlines(), ost.word_break == WordBreak::BreakAll);
                    for tk in toks {
                        if tk.e > tk.s || tk.sp_e > tk.sp_s {
                            col.atoms.push(Atom {
                                kind: AtomKind::Text { item, s: tk.s, e: tk.e, sp_e: tk.sp_e },
                                w: pos[tk.e] - pos[tk.s],
                                sp: pos[tk.sp_e] - pos[tk.sp_s] + {
                                    #[cfg(feature = "text-extra")]
                                    {
                                        if tk.sp_e > tk.e { ost.tx2.as_deref().map_or(0.0, |t| t.word_spacing) } else { 0.0 } // text-extra: word-spacing
                                    }
                                    #[cfg(not(feature = "text-extra"))]
                                    0.0
                                },
                                brk: tk.brk,
                                owner,
                            });
                        }
                        if tk.hard {
                            col.atoms.push(Atom { kind: AtomKind::Br, w: 0.0, sp: 0.0, brk: false, owner });
                        }
                    }
                    col.items.push(TextItem { text: s, run, style: ost.clone(), pos });
                }
                NodeKind::Element { tag, .. } => {
                    if self.cls(id) != Cls::Inline {
                        continue;
                    }
                    if tag == "br" {
                        col.atoms.push(Atom { kind: AtomKind::Br, w: 0.0, sp: 0.0, brk: false, owner });
                        col.ws.prev_space = true;
                        continue;
                    }
                    let sd = side(id);
                    let Some(style) = self.b.styles[id].clone() else { continue };
                    if tag == "img" || tag == "svg" || !matches!(sd.disp, SD::Inline) {
                        if let Some(root) = self.atomic(id) {
                            col.atomics.push((root, sd.va));
                            col.atoms.push(Atom { kind: AtomKind::Atomic(col.atomics.len() - 1), w: 0.0, sp: 0.0, brk: true, owner });
                            col.ws.prev_space = false;
                        }
                        continue;
                    }
                    // Plain inline box.
                    let parent_mt = match owner {
                        Some(o) => col.boxes[o].mt,
                        None => metrics_of(self.b.eng, ost),
                    };
                    let mt = metrics_of(self.b.eng, &style);
                    let (delta, mode) = va_delta(sd.va, &mt, &parent_mt);
                    let base_shift = owner.map(|o| col.boxes[o].shift).unwrap_or(0.0);
                    let bw = style.border_width;
                    let ib = IBox {
                        ml: px(style.margin[3]),
                        mr: px(style.margin[1]),
                        bl: bw[3],
                        br: bw[1],
                        pl: px(style.padding[3]),
                        pr: px(style.padding[1]),
                        pt: px(style.padding[0]),
                        pb: px(style.padding[2]),
                        bt: bw[0],
                        bb: bw[2],
                        mt,
                        shift: base_shift + delta,
                        mode,
                        style: style.clone(),
                    };
                    let bi = col.boxes.len();
                    let (l, r) = (ib.left(), ib.right());
                    col.boxes.push(ib);
                    col.atoms.push(Atom { kind: AtomKind::Start(bi), w: l, sp: 0.0, brk: false, owner: Some(bi) });
                    let kids = self.b.dom.nodes[id].children.clone();
                    self.collect(&kids, Some(bi), &style, col);
                    col.atoms.push(Atom { kind: AtomKind::End(bi), w: r, sp: 0.0, brk: false, owner: Some(bi) });
                }
                _ => {}
            }
        }
    }

    /// Builds an atomic inline in its own Taffy tree.
    fn atomic(&mut self, id: NodeId) -> Option<usize> {
        let saved = std::mem::replace(&mut self.b.tree, TaffyTree::new());
        self.members.push(vec![]);
        let root = self.element(id, false);
        let members = self.members.pop().unwrap_or_default();
        let tree = std::mem::replace(&mut self.b.tree, saved);
        let root = root?;
        let node = self.b.boxes[root].node;
        let orig = tree.style(node).ok()?.clone();
        self.detached.insert(root, Detached { tree, node, members, orig });
        Some(root)
    }
}

// ---------------------------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------------------------

fn run_tree(cx: &mut Cx, tree: &mut TaffyTree<usize>, node: TNode, avail: Size<AvailableSpace>) {
    tree.compute_layout_with_measure(node, avail, |inputs, _n, ctx, style| {
        taffy::compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, av| match ctx {
                Some(i) => measure(cx, *i, known, av),
                None => Size::ZERO,
            },
        )
    })
    .expect("layout");
}

fn measure(cx: &mut Cx, i: usize, known: Size<Option<f32>>, av: Size<AvailableSpace>) -> Size<f32> {
    #[cfg(feature = "table")]
    if let Some(s) = table_std::measure(cx, i, known, av) {
        return s; // table:
    }
    if cx.ifc.contains_key(&i) {
        let width = match (known.width, av.width) {
            (Some(w), _) => Some(w),
            (None, AvailableSpace::Definite(w)) => Some(w),
            (None, AvailableSpace::MinContent) => Some(0.0),
            (None, AvailableSpace::MaxContent) => None,
        };
        let lay = lay_lines(cx, i, width);
        return Size { width: known.width.unwrap_or_else(|| lay.width.ceil()), height: known.height.unwrap_or(lay.height) };
    }
    measure_box(&mut cx.b.boxes[i], cx.b.eng, known, av)
}

fn read_members(cx: &mut Cx, tree: &TaffyTree<usize>, members: &[usize]) {
    for &i in members {
        let Ok(l) = tree.layout(cx.b.boxes[i].node) else { continue };
        let l = *l;
        let bx = &mut cx.b.boxes[i];
        bx.x = l.location.x;
        bx.y = l.location.y;
        bx.w = l.size.width;
        bx.h = l.size.height;
        bx.border = [l.border.top, l.border.right, l.border.bottom, l.border.left];
        bx.padding = [l.padding.top, l.padding.right, l.padding.bottom, l.padding.left];
    }
    #[cfg(feature = "table")]
    table_std::finalize_tables(cx, members); // table: final table geometry
}

fn finalize_members(cx: &mut Cx, members: &[usize]) {
    for &i in members {
        if cx.ifc.contains_key(&i) {
            finalize_ifc(cx, i);
        }
    }
}

fn last_baseline(cx: &Cx, i: usize) -> Option<f32> {
    let b = &cx.b.boxes[i];
    if b.style.overflow_hidden {
        return None;
    }
    if let Some(d) = cx.ifc.get(&i) {
        return d.cache.as_ref().and_then(|c| c.1.last_base);
    }
    for &c in b.children.iter().rev() {
        if cx.b.boxes[c].style.position == Position::Absolute {
            continue;
        }
        if let Some(v) = last_baseline(cx, c) {
            return Some(cx.b.boxes[c].y + v);
        }
    }
    None
}

fn first_baseline(cx: &Cx, i: usize) -> Option<f32> {
    let b = &cx.b.boxes[i];
    if let Some(d) = cx.ifc.get(&i) {
        return d.cache.as_ref().and_then(|c| c.1.first_base);
    }
    for &c in b.children.iter() {
        if let Some(v) = first_baseline(cx, c) {
            return Some(cx.b.boxes[c].y + v);
        }
    }
    None
}

fn atomic_layout(cx: &mut Cx, root: usize, avail: Option<f32>) -> AR {
    let key = avail.map(|w| (w * 64.0).round() as i64);
    if let Some((k, r)) = cx.laid.get(&root) {
        if *k == key {
            return *r;
        }
    }
    let Some(mut det) = cx.detached.remove(&root) else {
        return AR { w: 0.0, h: 0.0, base: 0.0, ml: 0.0, mr: 0.0, mt: 0.0, mb: 0.0 };
    };
    let orig = det.orig.clone();
    let ms = cx.b.boxes[root].style.margin;
    let (ml, mr, mt, mb) = (px(ms[3]), px(ms[1]), px(ms[0]), px(ms[2]));
    let mut st = orig.clone();
    st.margin = taffy::Rect::zero();
    let h_av = AvailableSpace::MaxContent;
    let set = |det: &mut Detached, st: &taffy::Style| {
        let _ = det.tree.set_style(det.node, st.clone());
    };
    set(&mut det, &st);
    let auto_w = st.size.width.is_auto();
    let mut fit_w = 0.0f32;
    if auto_w {
        run_tree(cx, &mut det.tree, det.node, Size { width: AvailableSpace::MaxContent, height: h_av });
        let wmax = det.tree.layout(det.node).map(|l| l.size.width).unwrap_or(0.0);
        run_tree(cx, &mut det.tree, det.node, Size { width: AvailableSpace::MinContent, height: h_av });
        let wmin = det.tree.layout(det.node).map(|l| l.size.width).unwrap_or(0.0);
        let w = match avail {
            Some(a) => a.max(wmin).min(wmax),
            None => wmax,
        };
        fit_w = w;
        st.size.width = taffy::Dimension::length(w);
        st.box_sizing = taffy::BoxSizing::BorderBox;
        set(&mut det, &st);
    }
    let w_av = match (auto_w, avail) {
        (true, _) => AvailableSpace::Definite(fit_w),
        (false, Some(a)) => AvailableSpace::Definite(a),
        _ => AvailableSpace::MaxContent,
    };
    run_tree(cx, &mut det.tree, det.node, Size { width: w_av, height: h_av });
    #[cfg(feature = "float")]
    floatlay::settle(cx, &mut det.tree, root, det.node, Size { width: w_av, height: h_av }, &det.members); // float:
    read_members(cx, &det.tree, &det.members);
    cx.b.boxes[root].x = 0.0;
    cx.b.boxes[root].y = 0.0;
    let members = det.members.clone();
    cx.detached.insert(root, det);
    finalize_members(cx, &members);
    let (w, h) = (cx.b.boxes[root].w, cx.b.boxes[root].h);
    let base = last_baseline(cx, root).unwrap_or(h);
    let r = AR { w, h, base, ml, mr, mt, mb };
    cx.laid.insert(root, (key, r));
    r
}

fn lay_lines(cx: &mut Cx, idx: usize, width: Option<f32>) -> Rc<Lay> {
    let key = width.map(|w| (w * 64.0).round() as i64);
    if let Some((k, l)) = &cx.ifc[&idx].cache {
        if *k == key {
            return l.clone();
        }
    }
    let mut d = cx.ifc.remove(&idx).expect("ifc");
    let mut atoms = d.atoms.clone();
    let mut ars: Vec<AR> = vec![];
    for a in atoms.iter_mut() {
        if let AtomKind::Atomic(k) = a.kind {
            let ar = atomic_layout(cx, d.atomics[k].0, width);
            a.w = ar.w + ar.ml + ar.mr;
            ars.push(ar);
        }
    }
    let mut lay = Lay::default();
    if atoms.is_empty() {
        d.cache = Some((key, Rc::new(lay)));
        let r = d.cache.as_ref().unwrap().1.clone();
        cx.ifc.insert(idx, d);
        return r;
    }
    #[cfg(feature = "float")]
    let fslots = floatlay::slots(cx, idx, width, &atoms, &ars, &d); // float:
    // Lines beside floats come from the float pass; otherwise plain greedy breaking (with text-indent when compiled in).
    #[cfg(feature = "float")]
    let float_ranges: Option<Vec<(usize, usize)>> = fslots.as_ref().map(|s| s.iter().map(|l| (l.start, l.end)).collect()); // float:
    #[cfg(not(feature = "float"))]
    let float_ranges: Option<Vec<(usize, usize)>> = None;
    #[cfg(not(feature = "text-extra"))]
    let ranges = float_ranges.unwrap_or_else(|| break_lines(&atoms, width));
    #[cfg(feature = "text-extra")]
    let (ranges, line_offs) = match (float_ranges, d.tx2.as_deref()) {
        (Some(r), _) => {
            let o = vec![0.0; r.len()];
            (r, o)
        }
        // text-extra: text-indent
        (None, Some(t)) if t.indent != (0.0, 0.0) => indent_ranges(&atoms, width, t),
        (None, _) => {
            let r = break_lines(&atoms, width);
            let o = vec![0.0; r.len()];
            (r, o)
        }
    };
    #[cfg(feature = "text-extra")]
    let mut line_no = 0usize;
    let mut open: Vec<usize> = vec![];
    let mut y = 0.0f32;
    for (_li, (ls, le)) in ranges.into_iter().enumerate() {
        #[cfg(feature = "float")]
        if let Some(s) = fslots.as_ref().and_then(|s| s.get(_li)) {
            y = y.max(s.y); // float: line pushed below a float
        }
        let slice = &atoms[ls..le];
        let last_vis = slice.iter().rposition(|a| match a.kind {
            AtomKind::Text { .. } => a.w > 0.0,
            AtomKind::Atomic(_) => true,
            _ => false,
        });
        let mut x = 0.0f32;
        let mut has_content = false;
        let mut frags: Vec<(usize, f32, bool)> = open.iter().map(|&b| (b, 0.0, false)).collect();
        let mut touched: Vec<usize> = open.clone();
        let mut pieces: Vec<Piece> = vec![];
        let mut line_atomics: Vec<(usize, f32, f32)> = vec![]; // (k, x, shift)
        #[cfg(feature = "text-extra")]
        let mut gaps: Vec<f32> = vec![]; // text-extra: x positions after each inter-word space
        // x pass; Piece y fields are patched after the vertical pass.
        for (j, a) in slice.iter().enumerate() {
            match a.kind {
                AtomKind::Start(b) => {
                    frags.push((b, x + d.boxes[b].ml, true));
                    x += d.boxes[b].left();
                    touched.push(b);
                    open.push(b);
                }
                AtomKind::End(b) => {
                    x += d.boxes[b].right();
                    if let Some(p) = frags.iter().position(|f| f.0 == b) {
                        let f = frags.remove(p);
                        pieces.push(Piece::Frag { bx: b, x0: f.1, x1: x - d.boxes[b].mr, base: 0.0, first: f.2, last: true });
                    }
                    open.retain(|&o| o != b);
                }
                AtomKind::Text { item, s, e, sp_e } => {
                    let lead = !has_content && a.w == 0.0;
                    let add_sp = !lead && last_vis.is_some_and(|lv| j < lv);
                    let e_vis = if add_sp { sp_e } else { e };
                    if e_vis > s && !(lead) {
                        pieces.push(Piece::Text { item, s, e: e_vis, x, base: 0.0, owner: a.owner });
                    }
                    x += a.w + if add_sp { a.sp } else { 0.0 };
                    #[cfg(feature = "text-extra")]
                    if add_sp && a.sp > 0.0 {
                        gaps.push(x);
                    }
                    if a.w > 0.0 {
                        has_content = true;
                    }
                }
                AtomKind::Atomic(k) => {
                    let ar = ars[k];
                    line_atomics.push((k, x + ar.ml, 0.0));
                    x += a.w;
                    has_content = true;
                }
                AtomKind::Br => {}
            }
        }
        let line_w = x;
        for f in frags {
            pieces.push(Piece::Frag { bx: f.0, x0: f.1, x1: x, base: 0.0, first: f.2, last: false });
        }
        // vertical pass
        let strut = d.strut;
        let (mut top, mut bot) = (strut.top_ext, strut.bot_ext);
        touched.sort_unstable();
        touched.dedup();
        let mut aligned: Vec<(u8, f32)> = vec![];
        for &b in &touched {
            let ib = &d.boxes[b];
            if ib.mode == 0 {
                top = top.max(ib.shift + ib.mt.top_ext);
                bot = bot.max(ib.mt.bot_ext - ib.shift);
            } else {
                aligned.push((ib.mode, ib.mt.lh));
            }
        }
        let mut at_shift: Vec<(f32, u8)> = vec![];
        for &(k, _, _) in &line_atomics {
            let ar = ars[k];
            let owner = atoms.iter().find(|a| a.kind == AtomKind::Atomic(k)).and_then(|a| a.owner);
            let parent = owner.map(|o| d.boxes[o].mt).unwrap_or(strut);
            let base_shift = owner.map(|o| d.boxes[o].shift).unwrap_or(0.0);
            let own = Mt { asc: 0.0, desc: 0.0, lh: ar.h + ar.mt + ar.mb, size: parent.size, top_ext: ar.mt + ar.base, bot_ext: ar.h - ar.base + ar.mb };
            let (delta, mode) = va_delta(d.atomics[k].1, &own, &parent);
            let sh = base_shift + delta;
            at_shift.push((sh, mode));
            if mode == 0 {
                top = top.max(sh + own.top_ext);
                bot = bot.max(own.bot_ext - sh);
            } else {
                aligned.push((mode, own.lh));
            }
        }
        for (mode, h) in aligned {
            if h > top + bot {
                if mode == 1 {
                    bot = h - top;
                } else {
                    top = h - bot;
                }
            }
        }
        let line_h = top + bot;
        let base = y + top;
        #[cfg(feature = "text-extra")]
        let ind = {
            line_no += 1;
            line_offs[line_no - 1]
        };
        #[cfg(feature = "text-extra")]
        let width = width.map(|w| (w - ind).max(0.0));
        #[cfg(feature = "text-extra")]
        let last_line = le >= atoms.len() || matches!(slice.last().map(|a| &a.kind), Some(AtomKind::Br));
        #[cfg(feature = "text-extra")]
        let eff_align = if last_line { d.tx2.as_deref().and_then(|t| t.align_last).unwrap_or(if d.align == TextAlign::Justify { TextAlign::Left } else { d.align }) } else { d.align };
        #[cfg(not(feature = "text-extra"))]
        let eff_align = d.align;
        #[cfg(feature = "text-extra")]
        let line_w = {
            // text-extra: text-align: justify spreads the free space over the inter-word gaps (not the last line, not before a <br>)
            match width {
                Some(w) if eff_align == TextAlign::Justify && !gaps.is_empty() && line_w < w => {
                    let per = (w - line_w) / gaps.len() as f32;
                    let sh = |p: f32| per * gaps.iter().filter(|&&g| g <= p + 0.01).count() as f32;
                    for p in pieces.iter_mut() {
                        match p {
                            Piece::Text { x, .. } => *x += sh(*x),
                            Piece::Frag { x0, x1, .. } => {
                                *x1 += sh(*x1);
                                *x0 += sh(*x0);
                            }
                            _ => {}
                        }
                    }
                    for la in line_atomics.iter_mut() {
                        la.1 += sh(la.1);
                    }
                    w
                }
                _ => line_w,
            }
        };
        // align
        let off = match (width, eff_align) {
            (Some(w), TextAlign::Center) if line_w < w => (w - line_w) / 2.0,
            (Some(w), TextAlign::Right) if line_w < w => w - line_w,
            _ => 0.0,
        };
        #[cfg(feature = "float")]
        let off = match fslots.as_ref().and_then(|s| s.get(_li)) {
            Some(s) => s.x + crate::float::align_off(d.align, s.w, line_w), // float:
            None => off,
        };
        #[cfg(feature = "text-extra")]
        let off = off + ind;
        for p in pieces.iter_mut() {
            match p {
                Piece::Text { x, base: b, owner, .. } => {
                    *x += off;
                    *b = base - owner.map(|o| d.boxes[o].shift).unwrap_or(0.0);
                }
                Piece::Frag { x0, x1, base: b, .. } => {
                    *x0 += off;
                    *x1 += off;
                    *b = base;
                }
                _ => {}
            }
        }
        for (n, &(k, ax, _)) in line_atomics.iter().enumerate() {
            let ar = ars[k];
            let (sh, mode) = at_shift[n];
            let ay = match mode {
                1 => y + ar.mt,
                2 => y + line_h - ar.mb - ar.h,
                _ => base - sh - ar.base,
            };
            pieces.push(Piece::Atomic { k, x: ax + off, y: ay });
        }
        lay.pieces.extend(pieces);
        lay.width = lay.width.max(line_w);
        if lay.first_base.is_none() {
            lay.first_base = Some(base);
        }
        lay.last_base = Some(base);
        y += line_h;
    }
    lay.height = y;
    let lay = Rc::new(lay);
    d.cache = Some((key, lay.clone()));
    cx.ifc.insert(idx, d);
    lay
}

fn dummy_style(owner: &Style) -> Rc<Style> {
    Rc::new(Style::inherit_from(owner))
}

/// Turns the line layout of an IFC into synthetic child boxes.
fn finalize_ifc(cx: &mut Cx, idx: usize) {
    let w = cx.b.boxes[idx].w;
    let lay = lay_lines(cx, idx, Some(w));
    let mut d = cx.ifc.remove(&idx).expect("ifc");
    let mut frags: Vec<usize> = vec![];
    let mut texts: Vec<usize> = vec![];
    let mut atoms: Vec<usize> = vec![];
    // merge adjacent text pieces
    let mut merged: Vec<Piece> = vec![];
    for p in lay.pieces.iter() {
        if let (Some(Piece::Text { item: pi, s: ps, e: pe, x: px, base: pb, owner: po }), Piece::Text { item, s, e, x, base, owner }) = (merged.last_mut(), p) {
            #[cfg(feature = "text-extra")]
            let contiguous = ((*px + d.items[*pi].pos[*pe] - d.items[*pi].pos[*ps]) - *x).abs() < 0.05; // text-extra: justified gaps break a run
            #[cfg(not(feature = "text-extra"))]
            let contiguous = {
                let _ = (&ps, &px, &x);
                true
            };
            if *pi == *item && *pe == *s && *pb == *base && *po == *owner && contiguous {
                *pe = *e;
                continue;
            }
        }
        merged.push(p.clone());
    }
    for p in merged {
        match p {
            Piece::Frag { bx, x0, x1, base, first, last } => {
                let ib = &d.boxes[bx];
                let s = &ib.style;
                let visual = s.background_color.a > 0.0 || !s.bg_images.is_empty() || s.border_width.iter().any(|&b| b > 0.0) || !s.box_shadow.is_empty();
                if !visual {
                    continue;
                }
                let mut st = (**s).clone();
                st.margin = [Len::Px(0.0); 4];
                st.padding = [Len::Px(0.0); 4];
                st.width = Len::Auto;
                st.height = Len::Auto;
                st.position = Position::Static;
                st.inset = [Len::Auto; 4];
                st.transform = vec![];
                if !first {
                    st.border_width[3] = 0.0;
                }
                if !last {
                    st.border_width[1] = 0.0;
                }
                let bw = st.border_width;
                let fh = ib.mt.asc + ib.mt.desc + ib.pt + ib.pb + ib.bt + ib.bb;
                let top = base - ib.shift - ib.mt.asc - ib.pt - ib.bt;
                let c = cx.b.make_box(Rc::new(st), BoxKind::Container, vec![], "#inline", None);
                let bx2 = &mut cx.b.boxes[c];
                bx2.x = x0;
                bx2.y = top;
                bx2.w = (x1 - x0).max(0.0);
                bx2.h = fh;
                bx2.border = [bw[0], bw[1], bw[2], bw[3]];
                frags.push(c);
            }
            Piece::Text { item, s, e, x, base, .. } => {
                let it = &d.items[item];
                // A text block drops leading spaces, which would pull the words left by that much (and leave a double gap
                // after them). Skip the spaces here and start the piece where the first visible character belongs.
                let lead = it.text[s..e].len() - it.text[s..e].trim_start_matches(' ').len();
                let (s, x) = (s + lead, x + (it.pos[s + lead] - it.pos[s]));
                let text = it.text[s..e].to_string();
                if text.is_empty() {
                    continue;
                }
                let fw = it.pos[e] - it.pos[s];
                let block = TextBlock::new(vec![Run { text, style: it.run.clone() }], TextAlign::Left, WrapMode::None, None, false, it.run.size, it.run.line_height);
                let mut block = block;
                let (_, fh) = block.layout(cx.b.eng, None);
                let bo = block.lines().first().map(|l| l.baseline).unwrap_or(0.0);
                let st = dummy_style(&it.style);
                let c = cx.b.make_box(st, BoxKind::Text(block), vec![], "#text", None);
                let bx2 = &mut cx.b.boxes[c];
                bx2.x = x;
                bx2.y = base.round() - bo;
                bx2.w = fw.ceil() + 2.0;
                bx2.h = fh;
                texts.push(c);
            }
            Piece::Atomic { k, x, y } => {
                let root = d.atomics[k].0;
                cx.b.boxes[root].x = x;
                cx.b.boxes[root].y = y;
                atoms.push(root);
            }
        }
    }
    let mut kids = frags;
    kids.extend(texts);
    kids.extend(atoms);
    cx.b.boxes[idx].children = kids;
    d.cache = Some((Some((w * 64.0).round() as i64), lay));
    cx.ifc.insert(idx, d);
}

fn add_markers(lis: Vec<(usize, NodeId)>, cx: &mut Cx, root_members: &[usize]) {
    for (bi, id) in lis {
        if !root_members.contains(&bi) {
            continue;
        }
        let Some(style) = cx.b.styles[id].clone() else { continue };
        #[allow(unused_mut)]
        let mut kind = side(id).list;
        #[cfg(feature = "text-extra")]
        let mk = style.tx2.as_deref().and_then(|t| t.marker.clone()); // text-extra: list-style-type set, position
        #[cfg(feature = "text-extra")]
        if let Some(m) = &mk {
            if m.inside {
                continue;
            }
            kind = m.kind.clone();
        }
        if kind == "none" {
            continue;
        }
        let Some(fb) = first_baseline(cx, bi) else { continue };
        let pad_top = cx.b.boxes[bi].padding[0] + cx.b.boxes[bi].border[0];
        let _ = pad_top;
        let mt = metrics_of(cx.b.eng, &style);
        let base = fb.round();
        match kind.as_str() {
            "disc" | "circle" | "square" => {
                let a = mt.asc;
                let dsz = ((a * 2.0 / 3.0).floor() + 1.0) / 2.0;
                let dsz = dsz.floor().max(1.0);
                let mut st = Style::inherit_from(&style);
                if kind == "circle" {
                    st.border_width = [1.0; 4];
                    st.border_color = [style.color; 4];
                    st.border_style = [BorderStyle::Solid; 4];
                } else {
                    st.background_color = style.color;
                }
                if kind != "square" {
                    st.radius = [(Len::Pct(50.0), Len::Pct(50.0)); 4];
                }
                let c = cx.b.make_box(Rc::new(st), BoxKind::Container, vec![], "#marker", None);
                let b = &mut cx.b.boxes[c];
                b.w = dsz;
                b.h = dsz;
                b.x = -(dsz + 12.0);
                b.y = base - (a * 0.45).round();
                if kind == "circle" {
                    b.border = [1.0; 4];
                }
                cx.b.boxes[bi].children.push(c);
            }
            _ => {
                // numbered
                #[cfg(feature = "text-extra")]
                let ext_text = mk.as_ref().and_then(|m| crate::textx::label(&m.kind, m.n));
                #[cfg(not(feature = "text-extra"))]
                let ext_text: Option<String> = None;
                let n = {
                    let dom = cx.b.dom;
                    let parent = dom.nodes[id].parent;
                    let mut n = 0i32;
                    let mut start = 1;
                    if let Some(p) = parent {
                        if let Some(s) = dom.attr(p, "start").and_then(|v| v.trim().parse::<i32>().ok()) {
                            start = s;
                        }
                        for &sib in &dom.nodes[p].children {
                            if dom.tag(sib).is_some() && side(sib).disp == SD::ListItem {
                                n += 1;
                            }
                            if sib == id {
                                break;
                            }
                        }
                    }
                    start + n - 1
                };
                let label = match kind.as_str() {
                    "lower-alpha" => ((b'a' + ((n - 1).rem_euclid(26)) as u8) as char).to_string(),
                    "upper-alpha" => ((b'A' + ((n - 1).rem_euclid(26)) as u8) as char).to_string(),
                    _ => n.to_string(),
                };
                let text = ext_text.unwrap_or_else(|| format!("{label}. "));
                let run = cx.b.run_style(&style, false);
                let pos = shape_pos(cx.b.eng, &text, &run);
                let fw = pos[text.len()];
                let mut block = TextBlock::new(vec![Run { text, style: run.clone() }], TextAlign::Left, WrapMode::None, None, false, run.size, run.line_height);
                let (_, fh) = block.layout(cx.b.eng, None);
                let bo = block.lines().first().map(|l| l.baseline).unwrap_or(0.0);
                let c = cx.b.make_box(dummy_style(&style), BoxKind::Text(block), vec![], "#marker", None);
                let b = &mut cx.b.boxes[c];
                b.x = -fw;
                b.y = base - bo;
                b.w = fw.ceil() + 2.0;
                b.h = fh;
                cx.b.boxes[bi].children.push(c);
            }
        }
    }
}

/// Entry point (see the hook in `layout::build_and_layout`): returns the laid-out boxes and the root index.
pub fn build_and_layout_std(dom: &Dom, styles: &[Option<Rc<Style>>], root_style: &Style, eng: &mut TextEngine, opts: &BuildOptions) -> (Vec<LBox>, usize) {
    let b = Builder { dom, styles, eng, tree: TaffyTree::new(), boxes: vec![], images: HashMap::new() };
    let mut sd = Sd { b, members: vec![vec![]], ifc: HashMap::new(), detached: HashMap::new(), lis: vec![], #[cfg(feature = "float")] fl: floatlay::doc_has_floats(styles) };

    let html = dom.nodes[0].children.iter().copied().find(|&i| dom.tag(i) == Some("html"));
    let mut canvas: Option<Rc<Style>> = None;
    let mut kids_root = vec![];
    let mut html_box = None;
    if let Some(h) = html {
        let hs = styles[h].clone();
        let body = dom.nodes[h].children.iter().copied().find(|&i| dom.tag(i) == Some("body"));
        let has_bg = |s: &Style| s.background_color.a > 0.0 || !s.bg_images.is_empty();
        canvas = match (&hs, body.and_then(|b| styles[b].clone())) {
            (Some(hs), _) if has_bg(hs) => Some(hs.clone()),
            (_, Some(bs)) if has_bg(&bs) => Some(bs),
            _ => None,
        };
        if let Some(c) = sd.element(h, false) {
            html_box = Some(c);
            kids_root.push(c);
        }
        // Background propagation: the canvas paints it, the elements do not.
        let strip = |s: &Rc<Style>| {
            let mut n = (**s).clone();
            n.background_color = Rgba::TRANSPARENT;
            n.bg_images = vec![];
            Rc::new(n)
        };
        if let (Some(c), Some(hb)) = (&canvas, html_box) {
            if Rc::ptr_eq(c, hs.as_ref().unwrap()) {
                let ns = strip(&sd.b.boxes[hb].style);
                sd.b.boxes[hb].style = ns;
            } else if let Some(&bb) = sd.b.boxes[hb].children.iter().find(|&&c| sd.b.boxes[c].tag == "body") {
                let ns = strip(&sd.b.boxes[bb].style);
                sd.b.boxes[bb].style = ns;
            }
        }
    }
    let mut rs = root_style.clone();
    rs.display = Display::Block;
    rs.width = Len::Px(opts.width);
    rs.height = opts.height.map(Len::Px).unwrap_or(Len::Auto);
    rs.flex_shrink = 0.0;
    if let Some(c) = &canvas {
        rs.background_color = c.background_color;
        rs.bg_images = c.bg_images.clone();
        rs.bg_sizes = c.bg_sizes.clone();
        rs.bg_positions = c.bg_positions.clone();
        rs.bg_repeats = c.bg_repeats.clone();
    }
    if rs.background_color.a == 0.0 && rs.bg_images.is_empty() {
        if let Some(bg) = opts.background {
            rs.background_color = bg;
        }
    }
    let root = sd.mk(Rc::new(rs), BoxKind::Container, kids_root, "root", None);
    sd.patch(root, |t| t.display = taffy::Display::Block);

    let root_node = sd.b.boxes[root].node;
    let mut top = std::mem::replace(&mut sd.b.tree, TaffyTree::new());
    let members = sd.members[0].clone();
    let ifc = std::mem::take(&mut sd.ifc);
    let detached = std::mem::take(&mut sd.detached);
    #[cfg(feature = "float")]
    let fl = sd.fl;
    let mut cx = Cx { b: &mut sd.b, ifc, detached, laid: HashMap::new(), #[cfg(feature = "float")] flt: floatlay::new_map(), #[cfg(feature = "float")] has_floats: fl };
    let avail = Size { width: AvailableSpace::Definite(opts.width), height: opts.height.map(AvailableSpace::Definite).unwrap_or(AvailableSpace::MaxContent) };
    run_tree(&mut cx, &mut top, root_node, avail);
    #[cfg(feature = "float")]
    floatlay::settle(&mut cx, &mut top, root, root_node, avail, &members); // float:
    read_members(&mut cx, &top, &members);
    finalize_members(&mut cx, &members);
    #[cfg(feature = "multicol")]
    {
        // multicol: column widths, break positions and heights (re-runs layout)
        let mut host = McHost { cx: &mut cx, top: &mut top, root: root_node, avail, members: &members };
        crate::multicol::layout_passes(&mut host);
    }
    let lis = std::mem::take(&mut sd.lis);
    add_markers(lis, &mut cx, &members);
    #[cfg(feature = "multicol")]
    crate::multicol::slice_all(&mut cx.b.boxes); // multicol: split the flows into columns
    let boxes = std::mem::take(&mut cx.b.boxes);
    (boxes, root)
}

// multicol: host for the column passes (re-runs layout and refreshes the line boxes of every IFC)
#[cfg(feature = "multicol")]
struct McHost<'a, 'b, 'c> {
    cx: &'a mut Cx<'b, 'c>,
    top: &'a mut TaffyTree<usize>,
    root: TNode,
    avail: Size<AvailableSpace>,
    members: &'a [usize],
}

#[cfg(feature = "multicol")]
impl crate::multicol::Host for McHost<'_, '_, '_> {
    fn boxes(&mut self) -> &mut Vec<LBox> {
        &mut self.cx.b.boxes
    }
    fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style)) {
        let node = self.cx.b.boxes[idx].node;
        if let Ok(st) = self.top.style(node) {
            let mut st = st.clone();
            f(&mut st);
            let _ = self.top.set_style(node, st);
        }
    }
    fn run(&mut self) {
        run_tree(self.cx, self.top, self.root, self.avail);
        read_members(self.cx, self.top, self.members);
        finalize_members(self.cx, self.members);
    }
}
#[cfg(feature = "text-extra")]
/// Line ranges with `text-indent`: (ranges, indent offset per line).
fn indent_ranges(atoms: &[Atom], width: Option<f32>, tx: &crate::textx::Tx2) -> (Vec<(usize, usize)>, Vec<f32>) {
    let ind = tx.indent.0 + tx.indent.1 * width.unwrap_or(0.0);
    let (mut out, mut offs) = (vec![], vec![]);
    let (mut pos, mut first) = (0usize, true);
    while pos < atoms.len() || out.is_empty() {
        let indented = first != tx.hanging;
        let o = if indented { ind } else { 0.0 };
        let w = width.map(|w| (w - o).max(1.0));
        let (s, e) = break_lines(&atoms[pos..], w).first().copied().unwrap_or((0, 0));
        out.push((pos + s, pos + e));
        offs.push(o);
        let br = e > 0 && atoms[pos + e - 1].kind == AtomKind::Br;
        first = tx.each_line && br;
        if e == 0 {
            break;
        }
        pos += e;
    }
    (out, offs)
}
