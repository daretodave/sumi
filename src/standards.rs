//! Line boxes for both modes, and standards mode (`Options.standards`): browser block layout on top of Taffy.
//!
//! Block containers use Taffy's block layout. Inline content of a block is one "inline formatting context"
//! (IFC): a Taffy leaf whose measure function runs our own line breaker (`inline.rs`). After layout every IFC
//! is turned into synthetic child boxes (text fragments, inline-box backgrounds, atomic inlines) so the
//! regular painter draws them. Atomic inlines (inline-block, images, inline-flex...) live in detached Taffy trees.
//!
//! The default mode uses the same IFCs for inline content that plain text runs cannot draw (`Builder::plain`). What
//! differs between the modes (how elements are classified and how a box's inside is built) is behind the `Lines` trait.
// flow: this module is a child of `layout` (see the `#[path]` declarations there) so it can reuse its private items.

use super::inline::*;
use super::{apply_transform, measure_box, process_whitespace, BoxKind, BuildOptions, Builder, LBox, Level, WsState, SKIP_TAGS};
use crate::css::{Declaration, Len, Rgba};
use crate::html::{Dom, Node, NodeId, NodeKind};
use crate::style::*;
use crate::text::{Run, RunStyle, TextBlock, TextEngine, WrapMode};
use cosmic_text::{fontdb, Family, Style as FontStyle, Weight};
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

#[derive(Clone, Debug)]
pub struct Side {
    pub disp: SD,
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
    disp(id) == SD::ListItem
}

fn disp(id: NodeId) -> SD {
    SIDE.with(|s| s.borrow().get(&id).map_or(SD::Inline, |s| s.disp))
}

fn side(id: NodeId) -> Side {
    SIDE.with(|s| s.borrow().get(&id).cloned()).unwrap_or(Side { disp: SD::Inline, list: "disc".into() })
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

/// Records display / list-style for an element from its resolved declarations.
pub fn record(id: NodeId, parent: Option<NodeId>, resolved: &[(String, String)]) {
    let inherited = parent.map(|p| side(p).list).unwrap_or_else(|| "disc".into());
    let mut s = Side { disp: SD::Inline, list: inherited };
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
    if run.size <= 0.0 {
        return vec![0.0; text.len() + 1];
    }
    let line = text.replace('\n', " ");
    let mut block = TextBlock::new(vec![Run { text: line, style: run.clone() }], TextAlign::Left, WrapMode::None, None, false, run.size, run.line_height);
    block.layout(eng, None);
    block.offsets(text.len())
}

// ---------------------------------------------------------------------------------------------
// IFC data
// ---------------------------------------------------------------------------------------------

struct TextItem {
    /// Place in the document among everything in the line, for painting. (The same goes for `IBox` and `AtomBox`.)
    ord: usize,
    text: String,
    run: RunStyle,
    style: Rc<Style>,
    pos: Vec<f32>,
}

struct IBox {
    ord: usize,
    /// The inline box around this one.
    parent: Option<usize>,
    style: Rc<Style>,
    /// `position:relative` offset, including that of the inline boxes around it.
    offset: (f32, f32),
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
    /// Sets margins and padding. Percentages refer to the width of the block around the line.
    fn fit(&mut self, whole: f32) {
        let of = |l: Len| l.resolve(whole).unwrap_or(0.0);
        let s = &self.style;
        (self.ml, self.mr) = (of(s.margin[3]), of(s.margin[1]));
        (self.pt, self.pr, self.pb, self.pl) = (of(s.padding[0]), of(s.padding[1]), of(s.padding[2]), of(s.padding[3]));
    }
    fn has_percentages(&self) -> bool {
        self.style.margin.iter().chain(&self.style.padding).any(|l| matches!(l, Len::Pct(_)))
    }
    fn left(&self) -> f32 {
        self.ml + self.bl + self.pl
    }
    fn right(&self) -> f32 {
        self.mr + self.br + self.pr
    }
}

/// An atomic inline of a line.
struct AtomBox {
    ord: usize,
    root: usize,
    va: VA,
    /// Its own line height (what a percentage of `vertical-align` refers to).
    lh: f32,
    owner: Option<usize>,
}

/// What a block does with inline content that does not fit it.
#[derive(Clone, Copy, Default)]
struct Fit {
    /// `line-clamp`
    lines: Option<usize>,
    /// `text-overflow: ellipsis` on a box that clips
    ellipsis: bool,
    /// The "\u{2026}" text item, present when one of the two is set.
    dots: Option<usize>,
    /// `text-wrap: balance`
    balance: bool,
}

pub(super) struct IfcData {
    /// The element whose content this is.
    block: Option<NodeId>,
    items: Vec<TextItem>,
    atoms: Vec<Atom>,
    boxes: Vec<IBox>,
    atomics: Vec<AtomBox>,
    /// Out-of-flow boxes inside positioned inline boxes: (box that stands in for the containing block, inline box).
    outs: Vec<(usize, usize)>,
    /// Nothing in flow: the lines take no height.
    hollow: bool,
    /// The paragraph runs from right to left.
    rtl: bool,
    /// Sizes may be fractions of a pixel (the context stands in a line itself).
    exact: bool,
    strut: Mt,
    align: TextAlign,
    fit: Fit,
    #[cfg(feature = "text-extra")]
    tx2: Option<Rc<crate::textx::Tx2>>, // text-extra:
    cache: Option<(Option<i64>, Rc<Lay>)>,
}

#[derive(Clone, Debug)]
enum Piece {
    Text { item: usize, s: usize, e: usize, x: f32, base: f32, owner: Option<usize> },
    Frag { bx: usize, x0: f32, x1: f32, base: f32, first: bool, last: bool },
    Atomic { k: usize, x: f32, y: f32 },
    /// Static position of an out-of-flow box.
    Out { k: usize, x: f32, y: f32 },
    /// The hyphen of a word broken at a soft hyphen, in the style of that text item.
    Hyphen { item: usize, x: f32, base: f32, owner: Option<usize> },
}

#[derive(Debug, Default)]
struct Lay {
    pieces: Vec<Piece>,
    /// Number of pieces up to the end of each line.
    ends: Vec<usize>,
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

/// What is known about the layout of an atomic inline.
#[derive(Default)]
struct Laid {
    /// Results per available width. Boxes nested in boxes are measured at several widths per level; remembering each one
    /// keeps the work proportional to the nesting depth.
    sizes: Vec<(Option<i64>, AR)>,
    /// The width all its boxes are in place for.
    done: Option<Option<i64>>,
}

fn width_key(w: Option<f32>) -> Option<i64> {
    w.map(|w| (w * 64.0).round() as i64)
}

pub(super) struct Detached {
    tree: TaffyTree<usize>,
    node: TNode,
    members: Vec<usize>,
    orig: taffy::Style,
    /// Without text inside, the root stands on the baseline with its border edge (native controls), not its margin edge.
    border_edge: bool,
    /// Height of the block around the line, if definite: what percentage heights refer to.
    around: Option<f32>,
}

struct Cx<'a, 'b> {
    b: &'a mut Builder<'b>,
    ifc: HashMap<usize, IfcData>,
    detached: HashMap<usize, Detached>,
    laid: HashMap<usize, Laid>,
    /// Only sizes are wanted: do not turn line layouts into boxes yet.
    measuring: bool,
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

/// What the inline collector needs from the mode that builds the boxes (`Sd` or the default mode's `Builder`).
pub(super) trait Lines<'a> {
    fn b(&mut self) -> &mut Builder<'a>;
    /// `ids` with `display:contents` elements replaced by their children.
    fn flat(&self, ids: &[NodeId]) -> Vec<NodeId>;
    fn level(&self, id: NodeId) -> Level;
    /// Makes the leaf that stands for an inline formatting context.
    fn leaf(&mut self, style: Rc<Style>, text: Rc<str>) -> usize;
    /// Builds an element by the mode's own rules in a Taffy tree of its own and returns the root box. `out` wraps it in a
    /// box that stands in for its containing block.
    fn detach(&mut self, id: NodeId, out: bool) -> Option<usize>;
}

fn register(b: &mut Builder, root: Option<usize>, mut tree: TaffyTree<usize>, members: Vec<usize>) -> Option<usize> {
    let root = root?;
    tree.disable_rounding(); // fractions add up along a line; `snap` puts the edges on whole pixels at the end
    let node = b.boxes[root].node;
    let orig = tree.style(node).ok()?.clone();
    b.detached.insert(root, Detached { tree, node, members, orig, border_edge: false, around: None });
    Some(root)
}

impl<'a> Lines<'a> for Builder<'a> {
    fn b(&mut self) -> &mut Builder<'a> {
        self
    }
    fn flat(&self, ids: &[NodeId]) -> Vec<NodeId> {
        ids.to_vec()
    }
    fn level(&self, id: NodeId) -> Level {
        self.levels[id]
    }
    fn leaf(&mut self, style: Rc<Style>, text: Rc<str>) -> usize {
        self.make_box(style, BoxKind::Lines(text), vec![], "#ifc", None)
    }
    fn detach(&mut self, id: NodeId, out: bool) -> Option<usize> {
        let outer = self.begin_own(true);
        let mut root = self.build_element(id);
        if let (true, Some(r)) = (out, root) {
            root = Some(self.make_box(Rc::new(Style::default()), BoxKind::Container, vec![r], "#out", None));
        }
        let (tree, members) = self.end_own(outer);
        register(self, root, tree, members)
    }
}

/// `display:contents`: the element makes no box, its children take its place.
pub(super) fn is_contents(id: NodeId) -> bool {
    disp(id) == SD::Contents
}

/// Standards mode's flow level of an element by itself (see `layout::levels`).
pub(super) fn own_level(dom: &Dom, styles: &[Option<Rc<Style>>], id: NodeId) -> Level {
    let (Some(tag), Some(st)) = (dom.tag(id), styles[id].as_ref()) else { return Level::Skip };
    let disp = disp(id);
    if SKIP_TAGS.contains(&tag) || matches!(disp, SD::None | SD::Contents) {
        return Level::Skip;
    }
    if st.position == Position::Absolute {
        return Level::Abs;
    }
    #[cfg(feature = "float")]
    if crate::float::is_floated(st) {
        return Level::Block; // float: floats are blockified
    }
    #[cfg(feature = "table")]
    match table_std::cls(st) {
        1 => return Level::Atomic, // table: inline-table
        2 => return Level::Block,  // table: table and table parts
        _ => {}
    }
    match disp {
        SD::Block | SD::Flex | SD::Grid | SD::ListItem | SD::FlowRoot => Level::Block,
        _ if tag == "br" => Level::Br,
        SD::Inline if !super::is_replaced(tag) => Level::Inline,
        _ => Level::Atomic,
    }
}

struct Sd<'a> {
    b: Builder<'a>,
    members: Vec<Vec<usize>>,
    lis: Vec<(usize, NodeId)>,
    #[cfg(feature = "float")]
    fl: bool, // float: the document uses float
}

struct Col {
    items: Vec<TextItem>,
    atoms: Vec<Atom>,
    boxes: Vec<IBox>,
    atomics: Vec<AtomBox>,
    outs: Vec<(usize, usize)>,
    hoisted: Vec<NodeId>,
    ws: WsState,
    ord: usize,
}

impl Col {
    fn next(&mut self) -> usize {
        self.ord += 1;
        self.ord
    }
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
            if matches!(self.b.dom.nodes[i].kind, NodeKind::Element { .. }) && disp(i) == SD::Contents && !self.skipped(i) {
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
            Some(t) => SKIP_TAGS.contains(&t) || disp(id) == SD::None || self.b.styles[id].is_none(),
            None => false,
        }
    }

    fn block_children(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Vec<usize> {
        let ids = self.flatten(ids);
        let mut out = vec![];
        let mut pending: Vec<NodeId> = vec![];
        for id in ids {
            match &self.b.dom.nodes[id].kind {
                NodeKind::Text(_) => pending.push(id),
                NodeKind::Element { .. } => match self.b.levels[id] {
                    Level::Skip => {}
                    Level::Abs => {
                        if let Some(c) = self.element(id, false) {
                            out.push(c);
                        }
                    }
                    Level::Inline | Level::Atomic | Level::Br => pending.push(id),
                    Level::Block => {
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
                        if let Some(c) = make_ifc(self, parent, &[id]) {
                            out.push(c);
                        }
                    }
                }
                NodeKind::Element { .. } => {
                    if self.b.levels[id] != Level::Skip {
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
        if let Some(c) = make_ifc(self, parent, &ids) {
            #[cfg(feature = "float")]
            if self.fl {
                self.patch(c, |t| t.display = taffy::Display::Block); // float: IFC is an in-flow block so floats can sit beside it
            }
            out.push(c);
        }
        for id in std::mem::take(&mut self.b.hoisted) {
            out.extend(self.element(id, false));
        }
    }

    /// `item`: the element is a flex or grid item.
    fn element(&mut self, id: NodeId, item: bool) -> Option<usize> {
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
        let sd = disp(id);
        let kids = self.b.dom.nodes[id].children.clone();
        match sd {
            SD::Flex | SD::InlineFlex | SD::Grid | SD::InlineGrid => {
                let ch = self.flex_children(&style, &kids);
                let i = self.mk(style, BoxKind::Container, ch, &tag, None);
                #[cfg(feature = "forms")]
                if !item && crate::forms::fits_content(self.b.dom, id) {
                    self.patch(i, |t| t.justify_self = Some(taffy::AlignItems::START)); // forms: a control does not fill the line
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
                // (Items are formatting contexts anyway, and a clipping box could be squeezed below its content.)
                let bfc = !item && matches!(sd, SD::FlowRoot | SD::InlineBlock);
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
}

impl<'a> Lines<'a> for Sd<'a> {
    fn b(&mut self) -> &mut Builder<'a> {
        &mut self.b
    }
    fn flat(&self, ids: &[NodeId]) -> Vec<NodeId> {
        self.flatten(ids)
    }
    fn level(&self, id: NodeId) -> Level {
        self.b.levels[id]
    }
    fn leaf(&mut self, style: Rc<Style>, text: Rc<str>) -> usize {
        self.mk(style, BoxKind::Lines(text), vec![], "#ifc", None)
    }
    fn detach(&mut self, id: NodeId, out: bool) -> Option<usize> {
        let saved = std::mem::replace(&mut self.b.tree, TaffyTree::new());
        self.b.own.push(true);
        self.members.push(vec![]);
        let mut root = self.element(id, false);
        if let (true, Some(r)) = (out, root) {
            root = Some(self.mk(Rc::new(Style::default()), BoxKind::Container, vec![r], "#out", None));
        }
        let members = self.members.pop().unwrap_or_default();
        self.b.own.pop();
        let tree = std::mem::replace(&mut self.b.tree, saved);
        register(&mut self.b, root, tree, members)
    }
}

// ---------------------------------------------------------------------------------------------
// Collecting inline content
// ---------------------------------------------------------------------------------------------

/// `position:relative` offset of a box in a block of the given size (percentages of an unknown size count as unset).
fn rel_offset(s: &Style, w: Option<f32>, h: Option<f32>) -> (f32, f32) {
    let pick = |a: Len, b: Len, whole: Option<f32>| {
        let px = |l: Len| match l {
            Len::Px(p) => Some(p),
            Len::Pct(p) => whole.map(|w| w * p / 100.0),
            Len::Auto => None,
        };
        px(a).or(px(b).map(|p| -p)).unwrap_or(0.0)
    };
    if s.position == Position::Relative { (pick(s.inset[3], s.inset[1], w), pick(s.inset[0], s.inset[2], h)) } else { (0.0, 0.0) }
}

/// Builds the inline formatting context of a run of inline content, or None if it makes no line. Out-of-flow elements
/// whose containing block is not part of the line are left in `Builder::hoisted` for the caller.
pub(super) fn make_ifc<'a, H: Lines<'a>>(h: &mut H, parent: &Rc<Style>, ids: &[NodeId]) -> Option<usize> {
    let mut col = Col { items: vec![], atoms: vec![], boxes: vec![], atomics: vec![], outs: vec![], hoisted: vec![], ws: WsState { prev_space: true }, ord: 0 };
    #[cfg(feature = "text-extra")]
    if let Some(m) = parent.tx2.as_deref().and_then(|t| t.marker.clone()).filter(|m| m.inside && m.kind != "none") {
        // text-extra: list-style-position: inside, the marker is an inline run before the content
        let s = crate::textx::label(&m.kind, m.n).unwrap_or_else(|| crate::textx::shape_glyph(&m.kind).to_string());
        let run = h.b().run_style(parent, false);
        let pos = shape_pos(h.b().eng, &s, &run);
        let whole = AtomKind::Text { item: col.items.len(), s: 0, e: s.len(), sp_e: s.len() };
        col.items.push(TextItem { ord: 0, text: s, run, style: parent.clone(), pos });
        col.atoms.push(Atom::new(whole, 0.0, None));
        col.ws.prev_space = true;
    }
    collect(h, ids, None, parent, &mut col);
    let (text, rtl) = split_words(h.b(), parent, &mut col);
    let block = ids.first().and_then(|&i| h.b().dom.nodes[i].parent);
    let around = block.and_then(|p| h.b().definite_height(p));
    let b = h.b();
    for a in &col.atomics {
        if let Some(d) = b.detached.get_mut(&a.root) {
            d.around = around;
        }
    }
    b.hoisted = std::mem::take(&mut col.hoisted);
    // Whitespace and empty inline boxes make no line. The padding, border or margin of an empty box does.
    let hollow = !col.atoms.iter().any(|a| match a.kind {
        AtomKind::Text { item, s, e, .. } => !col.items[item].text[s..e].is_empty(),
        AtomKind::Start(b) | AtomKind::End(b) => a.w != 0.0 || col.boxes[b].has_percentages(),
        AtomKind::Atomic(_) | AtomKind::Br => true,
        AtomKind::Out(_) => false,
    });
    if hollow && col.outs.is_empty() {
        return None;
    }
    let mut fit = Fit { lines: parent.line_clamp, ellipsis: parent.text_ellipsis && parent.overflow_hidden, dots: None, balance: parent.tfx.balance };
    if fit.lines.is_some() || fit.ellipsis {
        let run = b.run_style(parent, false);
        let pos = shape_pos(b.eng, "\u{2026}", &run);
        fit.dots = Some(col.items.len());
        col.items.push(TextItem { ord: usize::MAX, text: "\u{2026}".into(), run, style: parent.clone(), pos });
    }
    let strut = metrics_of(b.eng, parent);
    // Without an explicit alignment a right-to-left paragraph starts at the right.
    let align = if rtl && parent.text_align == TextAlign::Left { TextAlign::Right } else { parent.text_align };
    let exact = b.own.last() == Some(&true);
    let idx = h.leaf(Rc::new(Style::inherit_from(parent)), text);
    let data = IfcData { block, items: col.items, atoms: col.atoms, boxes: col.boxes, atomics: col.atomics, outs: col.outs, hollow, rtl, exact, strut, align, fit, cache: None, #[cfg(feature = "text-extra")] tx2: parent.tx2.clone() };
    h.b().ifc.insert(idx, data);
    Some(idx)
}

fn collect<'a, H: Lines<'a>>(h: &mut H, ids: &[NodeId], owner: Option<usize>, ost: &Rc<Style>, col: &mut Col) {
    let dom = h.b().dom;
    for id in h.flat(ids) {
        let tag = match &dom.nodes[id].kind {
            NodeKind::Text(t) => {
                collect_text(h, t, owner, ost, col);
                continue;
            }
            NodeKind::Element { tag, .. } => tag,
            _ => continue,
        };
        let Some(style) = h.b().styles[id].clone() else { continue };
        match h.level(id) {
            Level::Skip | Level::Block => {}
            Level::Br => {
                col.atoms.push(Atom::new(AtomKind::Br, 0.0, owner));
                col.ws.prev_space = true;
            }
            Level::Abs => collect_out(h, id, &style, owner, col),
            Level::Atomic => {
                // Such a box is not the one that out-of-flow boxes inside are placed against, unless it is positioned.
                let mut loose = vec![];
                if !style.is_positioned() && !crate::borders::forms_stacking_context(&style) {
                    loose_boxes(h.b(), id, &mut loose);
                }
                for &o in &loose {
                    h.b().levels[o] = Level::Skip;
                }
                let root = h.detach(id, false);
                for &o in &loose {
                    h.b().levels[o] = Level::Abs;
                    if let Some(s) = h.b().styles[o].clone() {
                        collect_out(h, o, &s, owner, col);
                    }
                }
                let Some(root) = root else { continue };
                // Check boxes, radio buttons and sliders stand on the baseline with their border edge, not their margin edge.
                let native = tag == "input"
                    && match dom.attr(id, "type").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
                        Some("checkbox" | "radio") => dom.attr(id, "data-sumi-n").is_none(),
                        t => t == Some("range"),
                    };
                if let Some(d) = h.b().detached.get_mut(&root) {
                    d.border_edge = native;
                }
                col.atoms.push(Atom::new(AtomKind::Atomic(col.atomics.len()), 0.0, owner));
                let lh = metrics_of(h.b().eng, &style).lh;
                let ord = col.next();
                col.atomics.push(AtomBox { ord, root, va: style.valign, lh, owner });
                col.ws.prev_space = false;
            }
            Level::Inline => {
                let eng = &mut *h.b().eng;
                let around = owner.map(|o| &col.boxes[o]);
                let parent_mt = around.map_or_else(|| metrics_of(eng, ost), |o| o.mt);
                let mt = metrics_of(eng, &style);
                let (delta, mode) = va_delta(style.valign, &mt, &parent_mt);
                let (shift, (dx, dy)) = around.map_or((0.0, (0.0, 0.0)), |o| (o.shift, o.offset));
                let (rx, ry) = rel_offset(&style, None, None);
                let bw = style.border_width;
                let mut ib = IBox {
                    ord: col.next(),
                    parent: owner,
                    offset: (dx + rx, dy + ry),
                    ml: 0.0,
                    mr: 0.0,
                    bl: bw[3],
                    br: bw[1],
                    pl: 0.0,
                    pr: 0.0,
                    pt: 0.0,
                    pb: 0.0,
                    bt: bw[0],
                    bb: bw[2],
                    mt,
                    shift: shift + delta,
                    mode,
                    style: style.clone(),
                };
                ib.fit(0.0); // percentages follow once the width is known
                let bi = col.boxes.len();
                let (l, r) = (ib.left(), ib.right());
                col.boxes.push(ib);
                col.atoms.push(Atom::new(AtomKind::Start(bi), l, Some(bi)));
                collect(h, &dom.nodes[id].children, Some(bi), &style, col);
                col.atoms.push(Atom::new(AtomKind::End(bi), r, Some(bi)));
            }
        }
    }
}

/// An out-of-flow box in a line is placed against the nearest positioned inline box, or against the block around the line.
fn collect_out<'a, H: Lines<'a>>(h: &mut H, id: NodeId, style: &Style, owner: Option<usize>, col: &mut Col) {
    let mut cb = owner.filter(|_| !style.ext.as_ref().is_some_and(|e| e.fixed));
    while let Some(o) = cb.filter(|&o| !col.boxes[o].style.is_positioned()) {
        cb = col.boxes[o].parent;
    }
    match cb {
        Some(o) => {
            if let Some(stand_in) = h.detach(id, true) {
                col.atoms.push(Atom::new(AtomKind::Out(col.outs.len()), 0.0, owner));
                col.outs.push((stand_in, o));
            }
        }
        None => col.hoisted.push(id),
    }
}

/// Out-of-flow boxes below `id` whose place is given on both axes and that no positioned element below `id` holds.
fn loose_boxes(b: &Builder, id: NodeId, out: &mut Vec<NodeId>) {
    for &c in &b.dom.nodes[id].children {
        let Some(s) = b.style_of(c) else { continue };
        let set = |a: usize, z: usize| s.inset[a] != Len::Auto || s.inset[z] != Len::Auto;
        match b.levels[c] {
            Level::Abs if set(0, 2) && set(1, 3) => out.push(c),
            Level::Abs => {}
            _ if s.is_positioned() || crate::borders::forms_stacking_context(s) => {}
            _ => loose_boxes(b, c, out),
        }
    }
}

fn collect_text<'a, H: Lines<'a>>(h: &mut H, t: &str, owner: Option<usize>, ost: &Rc<Style>, col: &mut Col) {
    let mut s = process_whitespace(t, ost.white_space, &mut col.ws);
    s = apply_transform(&s, ost.text_transform);
    #[cfg(feature = "text-extra")]
    if !ost.white_space.collapses_spaces() {
        s = crate::textx::expand_tabs(&s, ost.tx2.as_deref().map_or(8.0, |t| t.tab)); // text-extra: tab-size
    }
    if s.is_empty() {
        return;
    }
    let run = h.b().run_style(ost, false);
    let pos = shape_pos(h.b().eng, &s, &run);
    let whole = AtomKind::Text { item: col.items.len(), s: 0, e: s.len(), sp_e: s.len() };
    let ord = col.next();
    col.items.push(TextItem { ord, text: s, run, style: ost.clone(), pos });
    col.atoms.push(Atom::new(whole, 0.0, owner));
}

/// Cuts the collected text into words. Break points and text direction depend on what stands next to each other across
/// element boundaries, so they are found in the text of the whole context, with a placeholder for every atomic inline.
/// Returns that text and whether it runs from right to left.
fn split_words(b: &mut Builder, outer: &Style, col: &mut Col) -> (Rc<str>, bool) {
    let mut full = String::new();
    let raw = std::mem::take(&mut col.atoms);
    let mut from = Vec::with_capacity(raw.len());
    for a in &raw {
        from.push(full.len());
        match a.kind {
            AtomKind::Text { item, .. } => full.push_str(&col.items[item].text),
            AtomKind::Atomic(_) => full.push('\u{fffc}'),
            AtomKind::Br => full.push('\n'),
            _ => {}
        }
    }
    let breaks = break_points(&full);
    // Whether lines wrap between two neighbours is up to the closest box around both, not to either of them.
    let content: Vec<usize> = (0..raw.len()).filter(|&i| matches!(raw[i].kind, AtomKind::Text { .. } | AtomKind::Atomic(_))).collect();
    let mut joint = vec![false; raw.len()];
    for w in content.windows(2) {
        let chain = |mut o: Option<usize>| {
            let mut v = vec![];
            while let Some(b) = o {
                v.push(b);
                o = col.boxes[b].parent;
            }
            v
        };
        let mine = chain(raw[w[0]].owner);
        let shared = chain(raw[w[1]].owner).into_iter().find(|b| mine.contains(b));
        joint[w[0]] = shared.map_or(outer.white_space, |b| col.boxes[b].style.white_space).wraps();
    }
    let bidi = has_rtl(&full).then(|| unicode_bidi::BidiInfo::new(&full, None));
    let level = |p: usize| bidi.as_ref().and_then(|b| b.levels.get(p)).map_or(0, |l| l.number());
    for ((a, from), joint) in raw.into_iter().zip(from).zip(joint) {
        let AtomKind::Text { item, .. } = a.kind else {
            let brk = joint && breaks[(from + '\u{fffc}'.len_utf8()).min(full.len())];
            col.atoms.push(Atom { brk, level: (level(from), level(from)), ..a });
            continue;
        };
        let TextItem { text, pos, style, run, .. } = &col.items[item];
        let wsm = style.white_space;
        #[cfg(feature = "text-extra")]
        let word_sp = style.tx2.as_deref().map_or(0.0, |t| t.word_spacing); // text-extra: word-spacing
        #[cfg(not(feature = "text-extra"))]
        let word_sp = 0.0;
        let anywhere = style.word_break == WordBreak::BreakAll;
        let end_brk = joint && (breaks[from + text.len()] || text.ends_with(' '));
        if end_brk && text.trim_matches('\u{200b}').is_empty() {
            // Nothing but a place to break (<wbr>): it belongs to what stands before.
            if let Some(a) = col.atoms.iter_mut().rev().find(|a| matches!(a.kind, AtomKind::Text { .. } | AtomKind::Atomic(_))) {
                a.brk = true;
                continue;
            }
        }
        for tk in tokenize(text, wsm.collapses_spaces(), wsm.wraps(), wsm.keeps_newlines(), |p| breaks[from + p] || (anywhere && p < text.len() && cut_ok(text, p))) {
            let sp = pos[tk.sp_e] - pos[tk.sp_s] + if tk.sp_e > tk.e { word_sp } else { 0.0 };
            let brk = if tk.sp_e == text.len() { end_brk } else { tk.brk };
            let hyphen = if brk && text[..tk.e].ends_with('\u{ad}') { shape_pos(b.eng, "-", run)[1] } else { 0.0 };
            // One atom per direction. Only the last one carries the space and the break.
            let mut s = tk.s;
            for p in (tk.s + 1..tk.e).filter(|&p| text.is_char_boundary(p) && level(from + p) != level(from + p - 1)) {
                col.atoms.push(Atom { level: (level(from + s), level(from + s)), ..Atom::new(AtomKind::Text { item, s, e: p, sp_e: p }, pos[p] - pos[s], a.owner) });
                s = p;
            }
            if tk.e > s || tk.sp_e > tk.sp_s {
                let at = |p: usize| level(from + p.min(text.len().saturating_sub(1)));
                let lv = (at(if tk.e > s { s } else { tk.sp_s }), at(tk.sp_s));
                col.atoms.push(Atom { kind: AtomKind::Text { item, s, e: tk.e, sp_e: tk.sp_e }, w: pos[tk.e] - pos[s], sp, brk, owner: a.owner, hyphen, level: lv });
            }
            if tk.hard {
                col.atoms.push(Atom::new(AtomKind::Br, 0.0, a.owner));
            }
        }
    }
    let rtl = bidi.as_ref().and_then(|b| b.paragraphs.first()).is_some_and(|p| p.level.is_rtl());
    (full.replace('\u{fffc}', "").into(), rtl)
}

// ---------------------------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------------------------

fn run_tree(cx: &mut Cx, tree: &mut TaffyTree<usize>, node: TNode, avail: Size<AvailableSpace>) {
    tree.compute_layout_with_measure(node, avail, |inputs, _n, ctx, style| {
        let (parent, leaf) = (inputs.parent_size.width, ctx.copied());
        let mut out = taffy::compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, av| match leaf {
                Some(i) => measure(cx, i, known, av),
                None => Size::ZERO,
            },
        );
        if let (true, Some(i)) = (cx.b.baselines, leaf) {
            out.baselines = if cx.ifc.contains_key(&i) {
                let lay = lay_lines(cx, i, Some(out.size.width));
                taffy::Baselines { first: lay.first_base, last: lay.last_base }
            } else {
                super::text_baselines(&mut cx.b.boxes[i], cx.b.eng, out.size.width, parent)
            };
        }
        out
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
        let natural = if cx.ifc[&i].exact { (lay.width * 64.0).ceil() / 64.0 } else { lay.width.ceil() };
        return Size { width: known.width.unwrap_or(natural), height: known.height.unwrap_or(lay.height) };
    }
    measure_box(&mut cx.b.boxes[i], cx.b.eng, known, av)
}

fn read_members(cx: &mut Cx, tree: &TaffyTree<usize>, members: &[usize]) {
    for &i in members {
        let Ok(l) = tree.layout(cx.b.boxes[i].node) else { continue };
        let l = *l;
        let bx = &mut cx.b.boxes[i];
        bx.exact_w = tree.unrounded_layout(bx.node).size.width;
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

/// Percentage heights in a line may refer to a block that got its height from the layout around it. Now that this height is
/// known the lines are set again with it. The block keeps its size, as in a browser.
fn settle_heights(cx: &mut Cx, members: &[usize]) {
    let waits = |cx: &Cx, i: usize| {
        cx.ifc.get(&i).is_some_and(|d| {
            d.atomics.iter().any(|a| {
                let s = &cx.b.boxes[a.root].style;
                [s.height, s.min_height, s.max_height].iter().any(|l| matches!(l, Len::Pct(_))) && cx.detached.get(&a.root).is_some_and(|d| d.around.is_none())
            })
        })
    };
    if !members.iter().any(|&i| waits(cx, i)) {
        return;
    }
    for &p in members {
        for i in cx.b.boxes[p].children.clone() {
            if !waits(cx, i) || !cx.ifc[&i].block.is_some_and(|e| cx.b.settled_height(e)) {
                continue;
            }
            let b = &cx.b.boxes[p];
            let h = (b.h - b.border[0] - b.border[2] - b.padding[0] - b.padding[2]).max(0.0);
            let Some(d) = cx.ifc.get_mut(&i) else { continue };
            d.cache = None;
            for a in &d.atomics {
                cx.laid.remove(&a.root);
                if let Some(d) = cx.detached.get_mut(&a.root) {
                    d.around = Some(h);
                }
            }
        }
    }
}

/// Turns the line layout of every inline formatting context among `members` into boxes.
fn finalize_members(cx: &mut Cx, members: &[usize]) {
    settle_heights(cx, members);
    for &i in members {
        if cx.ifc.contains_key(&i) {
            finalize_ifc(cx, i);
        }
    }
}

/// Brings text and lines to the final width of their boxes. Taffy may have answered its last question from its own cache.
fn settle_members(cx: &mut Cx, members: &[usize]) {
    for &i in members {
        if cx.ifc.contains_key(&i) {
            let w = cx.b.boxes[i].line_width();
            lay_lines(cx, i, Some(w));
        } else {
            let Builder { boxes, eng, .. } = &mut *cx.b;
            let b = &mut boxes[i];
            let w = b.line_width() - b.border[1] - b.border[3] - b.padding[1] - b.padding[3];
            if let BoxKind::Text(t) = &mut b.kind {
                if !t.is_empty() {
                    t.layout(eng, Some(w.max(0.0)));
                }
            }
        }
    }
}

/// Distance from the top of a box to the baseline of its text: of the last line, or of the first with `last` off.
fn baseline(cx: &Cx, i: usize, last: bool) -> Option<f32> {
    let b = &cx.b.boxes[i];
    if let Some(d) = cx.ifc.get(&i) {
        return d.cache.as_ref().and_then(|c| if last { c.1.last_base } else { c.1.first_base });
    }
    if last && wraps_table(cx, i) {
        return None; // a table lends the block around it no baseline
    }
    if let BoxKind::Text(t) = &b.kind {
        let lines = t.lines();
        if let Some(l) = if last { lines.last() } else { lines.first() } {
            return Some(b.border[0] + b.padding[0] + l.baseline);
        }
    }
    let mut kids = b.children.iter().copied().filter(|&c| cx.b.boxes[c].style.position != Position::Absolute);
    let at = |c: usize, y: f32| Some(cx.b.boxes[c].y + y);
    if matches!(b.style.display, Display::Flex | Display::Grid) || (b.style.display == Display::Auto && b.style.flex_props_set) {
        // A flex or grid container has the baseline of its first item, or else that item's bottom edge.
        let c = kids.next()?;
        return at(c, baseline(cx, c, false).unwrap_or(cx.b.boxes[c].h));
    }
    if last && b.style.overflow_hidden {
        return None;
    }
    if last { kids.rev().find_map(|c| at(c, baseline(cx, c, true)?)) } else { kids.find_map(|c| at(c, baseline(cx, c, false)?)) }
}

/// Whether a box is the outer box of a table.
fn wraps_table(cx: &Cx, i: usize) -> bool {
    #[cfg(feature = "table")]
    return cx.b.boxes[i].children.first().is_some_and(|&c| crate::layout::table::is_table(c));
    #[cfg(not(feature = "table"))]
    return { let _ = (cx, i); false };
}

/// Size, margins and baseline of an atomic inline in a line of the given width.
fn atomic_size(cx: &mut Cx, root: usize, avail: Option<f32>) -> AR {
    let key = width_key(avail);
    if let Some((_, r)) = cx.laid.get(&root).and_then(|l| l.sizes.iter().find(|s| s.0 == key)) {
        return *r;
    }
    let outer = std::mem::replace(&mut cx.measuring, true);
    let r = atomic_run(cx, root, avail);
    cx.measuring = outer;
    let l = cx.laid.entry(root).or_default();
    l.done = None;
    l.sizes.push((key, r));
    r
}

/// Puts every box of an atomic inline in place for the width of its line.
fn atomic_finish(cx: &mut Cx, root: usize, avail: Option<f32>) {
    let key = width_key(avail);
    if cx.laid.get(&root).is_some_and(|l| l.done == Some(key)) {
        return;
    }
    atomic_run(cx, root, avail);
    if let Some(members) = cx.detached.get(&root).map(|d| d.members.clone()) {
        finalize_members(cx, &members);
    }
    cx.laid.entry(root).or_default().done = Some(key);
}

fn atomic_run(cx: &mut Cx, root: usize, avail: Option<f32>) -> AR {
    let Some(mut det) = cx.detached.remove(&root) else {
        return AR { w: 0.0, h: 0.0, base: 0.0, ml: 0.0, mr: 0.0, mt: 0.0, mb: 0.0 };
    };
    let s = cx.b.boxes[root].style.clone();
    // At width 0 the question is how narrow the content can get. A percentage says nothing about that, except for images and
    // the like: those shrink with the line.
    let shrinks = matches!(cx.b.boxes[root].tag.as_str(), "img" | "svg" | "input" | "select" | "textarea" | "progress" | "meter");
    let whole = avail.filter(|&w| w > 0.0 || shrinks);
    // Percentages refer to the block around the line, not to the space the box ends up with.
    let of = |l: Len, whole: Option<f32>| match (l, whole) {
        (Len::Pct(p), Some(w)) => Len::Px(w * p / 100.0),
        (Len::Pct(_), None) => Len::Auto,
        (l, _) => l,
    };
    let pct = |l: Len| matches!(l, Len::Pct(_));
    let [mt, mr, mb, ml] = s.margin.map(|l| px(of(l, whole)));
    let mut st = det.orig.clone();
    st.margin = taffy::Rect::zero();
    st.inset = taffy::Rect::auto();
    for (l, slot, whole) in [
        (s.width, &mut st.size.width, whole),
        (s.height, &mut st.size.height, det.around),
    ] {
        if pct(l) {
            *slot = super::dim(of(l, whole));
        }
    }
    for (l, slot, whole) in [
        (s.min_width, &mut st.min_size.width, whole),
        (s.max_width, &mut st.max_size.width, whole),
        (s.min_height, &mut st.min_size.height, det.around),
        (s.max_height, &mut st.max_size.height, det.around),
    ] {
        if pct(l) {
            *slot = super::lpa(of(l, whole));
        }
    }
    for (l, slot) in s.padding.iter().zip([&mut st.padding.top, &mut st.padding.right, &mut st.padding.bottom, &mut st.padding.left]) {
        if pct(*l) {
            *slot = super::lp(of(*l, whole));
        }
    }
    let h_av = AvailableSpace::MaxContent;
    let _ = det.tree.set_style(det.node, st.clone());
    let mut w_av = avail.map_or(AvailableSpace::MaxContent, AvailableSpace::Definite);
    if st.size.width.is_auto() {
        // shrink-to-fit
        let mut inset = 0.0;
        let mut width_in = |space: AvailableSpace| {
            run_tree(cx, &mut det.tree, det.node, Size { width: space, height: h_av });
            det.tree.layout(det.node).map_or(0.0, |l| {
                inset = l.padding.left + l.padding.right + l.border.left + l.border.right;
                l.size.width
            })
        };
        let mut w = width_in(AvailableSpace::MaxContent);
        if let Some(room) = avail.map(|a| (a - ml - mr).max(0.0)).filter(|&r| r < w) {
            w = width_in(AvailableSpace::MinContent).max(room).min(w);
        }
        st.size.width = taffy::Dimension::length(if s.border_box { w } else { (w - inset).max(0.0) });
        let _ = det.tree.set_style(det.node, st);
        w_av = AvailableSpace::Definite(avail.unwrap_or(w));
    }
    run_tree(cx, &mut det.tree, det.node, Size { width: w_av, height: h_av });
    #[cfg(feature = "float")]
    floatlay::settle(cx, &mut det.tree, root, det.node, Size { width: w_av, height: h_av }, &det.members); // float:
    read_members(cx, &det.tree, &det.members);
    settle_members(cx, &det.members);
    cx.b.boxes[root].x = 0.0;
    cx.b.boxes[root].y = 0.0;
    let (w, h) = (cx.b.boxes[root].w, cx.b.boxes[root].h);
    // Without text inside, the bottom margin edge sits on the baseline.
    // An inline-table stands on the baseline of its first row, everything else on that of its last line.
    let base = baseline(cx, root, !wraps_table(cx, root)).unwrap_or(if det.border_edge { h } else { h + mb });
    cx.detached.insert(root, det);
    AR { w, h, base, ml, mr, mt, mb }
}

/// One line after the horizontal pass (vertical positions are filled in later).
#[derive(Default)]
struct Row {
    pieces: Vec<Piece>,
    /// (atomic, x)
    atomics: Vec<(usize, f32)>,
    w: f32,
    /// Inline boxes with a part on this line.
    touched: Vec<usize>,
    /// x positions after each inter-word space (`text-align: justify`).
    gaps: Vec<f32>,
}

/// Places the atoms of one line from left to right. `open` holds the inline boxes that reach across line ends. With
/// `dots` (text item, limit) content past the limit is hidden, except for the first thing on the line, and that text item
/// follows what is left. Inline boxes keep the size they have with all their content.
fn place_row(d: &IfcData, slice: &[Atom], ars: &[AR], open: &mut Vec<usize>, dots: Option<(usize, f32)>) -> Row {
    if d.rtl || slice.iter().any(|a| a.level != (0, 0)) {
        return match dots {
            None => place_bidi_row(d, slice, ars, open),
            Some((item, limit)) => {
                let (kept, later) = cut_atoms(d, slice, item, limit);
                let row = place_bidi_row(d, &kept, ars, open);
                open.extend(later);
                row
            }
        };
    }
    let last_vis = slice.iter().rposition(|a| match a.kind {
        AtomKind::Text { .. } => a.w > 0.0,
        AtomKind::Atomic(_) => true,
        _ => false,
    });
    let mut row = Row { touched: open.clone(), ..Row::default() };
    let mut frags: Vec<(usize, f32, bool)> = open.iter().map(|&b| (b, 0.0, false)).collect();
    let mut x = 0.0f32;
    let mut has_content = false;
    let mut cut: Option<f32> = None; // where the visible content ends
    let over = |end: f32| dots.is_some_and(|(_, limit)| end > limit + 0.01);
    for (j, a) in slice.iter().enumerate() {
        match a.kind {
            AtomKind::Start(b) => {
                row.touched.push(b);
                open.push(b);
                frags.push((b, x + d.boxes[b].ml, true));
                x += d.boxes[b].left();
            }
            AtomKind::End(b) => {
                x += d.boxes[b].right();
                if let Some(p) = frags.iter().position(|f| f.0 == b) {
                    let f = frags.remove(p);
                    row.pieces.push(Piece::Frag { bx: b, x0: f.1, x1: x - d.boxes[b].mr, base: 0.0, first: f.2, last: true });
                }
                open.retain(|&o| o != b);
            }
            AtomKind::Text { item, s, e, sp_e } => {
                let TextItem { text, pos, style, .. } = &d.items[item];
                // Spaces at the start of a line go, unless `white-space` keeps them.
                let lead = !has_content && a.w == 0.0 && style.white_space.collapses_spaces();
                let add_sp = !lead && last_vis.is_some_and(|lv| j < lv);
                let e_vis = if add_sp { sp_e } else { e };
                let adv = a.w + if add_sp { a.sp } else { 0.0 };
                if cut.is_none() && !lead && over(x + adv) {
                    let mut stops = text[s..e_vis].char_indices().map(|(i, c)| s + i + c.len_utf8()).filter(|&k| k == e_vis || cut_ok(text, k)).peekable();
                    let first = stops.peek().copied().filter(|_| !has_content);
                    let keep = stops.take_while(|&k| !over(x + pos[k] - pos[s])).last().or(first).unwrap_or(s);
                    if keep > s {
                        row.pieces.push(Piece::Text { item, s, e: keep, x, base: 0.0, owner: a.owner });
                    }
                    cut = Some(x + pos[keep] - pos[s]);
                } else if cut.is_none() && !lead && e_vis > s {
                    row.pieces.push(Piece::Text { item, s, e: e_vis, x, base: 0.0, owner: a.owner });
                }
                x += adv;
                if add_sp && a.sp > 0.0 {
                    row.gaps.push(x);
                }
                has_content |= a.w > 0.0 || (!style.white_space.collapses_spaces() && adv > 0.0);
            }
            AtomKind::Atomic(k) => {
                if cut.is_none() && has_content && over(x + a.w) {
                    cut = Some(x);
                }
                if cut.is_none() {
                    row.atomics.push((k, x + ars[k].ml));
                }
                x += a.w;
                has_content = true;
            }
            AtomKind::Out(k) => row.pieces.push(Piece::Out { k, x, y: 0.0 }),
            AtomKind::Br => {}
        }
    }
    for f in frags {
        row.pieces.push(Piece::Frag { bx: f.0, x0: f.1, x1: x, base: 0.0, first: f.2, last: false });
    }
    if let Some((item, _)) = dots {
        let TextItem { text, pos, .. } = &d.items[item];
        let at = cut.unwrap_or(x);
        row.pieces.push(Piece::Text { item, s: 0, e: text.len(), x: at, base: 0.0, owner: None });
        x = x.max(at + pos[text.len()]);
    } else if let Some((Atom { kind: AtomKind::Text { item, .. }, hyphen, owner, .. }, true)) = slice.iter().rev().find(|a| !matches!(a.kind, AtomKind::End(_))).map(|a| (a, a.hyphen > 0.0)) {
        row.pieces.push(Piece::Hyphen { item: *item, x, base: 0.0, owner: *owner });
        x += hyphen;
    }
    row.w = x;
    row
}

/// The part of a line, in reading order, that fits in `limit`, followed by the ellipsis (text item `dots`). At least the first
/// thing on the line stays. Also returns the inline boxes that start after the cut and go on in the next line.
fn cut_atoms(d: &IfcData, slice: &[Atom], dots: usize, limit: f32) -> (Vec<Atom>, Vec<usize>) {
    let mut kept: Vec<Atom> = vec![];
    let mut later: Vec<usize> = vec![];
    let (mut x, mut cut, mut has_content) = (0.0f32, false, false);
    let over = |end: f32| end > limit + 0.01;
    for a in slice {
        match a.kind {
            AtomKind::Start(b) if cut => later.push(b),
            AtomKind::End(b) if later.contains(&b) => later.retain(|&l| l != b),
            AtomKind::Start(_) | AtomKind::End(_) | AtomKind::Out(_) => {
                x += a.w;
                kept.push(a.clone());
            }
            AtomKind::Text { item, s, e, .. } if !cut => {
                let TextItem { text, pos, .. } = &d.items[item];
                if !over(x + a.w) {
                    // the space after a word may be what does not fit any more
                    cut = over(x + a.w + a.sp);
                    x += a.w + if cut { 0.0 } else { a.sp };
                    kept.push(Atom { sp: if cut { 0.0 } else { a.sp }, ..a.clone() });
                } else {
                    cut = true;
                    let mut stops = text[s..e].char_indices().map(|(i, c)| s + i + c.len_utf8()).filter(|&k| k == e || cut_ok(text, k)).peekable();
                    let first = stops.peek().copied().filter(|_| !has_content);
                    if let Some(k) = stops.take_while(|&k| !over(x + pos[k] - pos[s])).last().or(first) {
                        kept.push(Atom { kind: AtomKind::Text { item, s, e: k, sp_e: k }, w: pos[k] - pos[s], sp: 0.0, ..a.clone() });
                    }
                }
                has_content |= a.w > 0.0;
            }
            AtomKind::Atomic(_) if !cut => {
                cut = has_content && over(x + a.w);
                if !cut {
                    x += a.w;
                    kept.push(a.clone());
                    has_content = true;
                }
            }
            _ => {}
        }
    }
    let TextItem { text, pos, .. } = &d.items[dots];
    let level = d.rtl as u8;
    kept.push(Atom { level: (level, level), ..Atom::new(AtomKind::Text { item: dots, s: 0, e: text.len(), sp_e: text.len() }, pos[text.len()], None) });
    (kept, later)
}

/// `place_row` for a line with right-to-left text: its parts are placed in visual order. (No kept leading spaces here.)
fn place_bidi_row(d: &IfcData, slice: &[Atom], ars: &[AR], open: &mut Vec<usize>) -> Row {
    let solid = |a: &Atom| matches!(a.kind, AtomKind::Text { .. } if a.w > 0.0) || matches!(a.kind, AtomKind::Atomic(_));
    let (first, last) = (slice.iter().position(solid), slice.iter().rposition(solid));
    let mut row = Row { touched: open.clone(), ..Row::default() };
    // (atom, whether this is the space after it, level); the edges of inline boxes go with the content next to them
    let mut parts: Vec<(usize, bool, u8)> = vec![];
    for (j, a) in slice.iter().enumerate() {
        let near = |k: Option<usize>| k.map_or(0, |k| slice[k].level.0);
        match a.kind {
            AtomKind::Text { .. } => {
                if a.w > 0.0 {
                    parts.push((j, false, a.level.0));
                }
                if a.sp > 0.0 && first.is_some_and(|f| j >= f) && last.is_some_and(|l| j < l) {
                    parts.push((j, true, a.level.1));
                }
            }
            AtomKind::Atomic(_) => parts.push((j, false, a.level.0)),
            AtomKind::Start(b) => {
                row.touched.push(b);
                open.push(b);
                parts.push((j, false, near(slice[j..].iter().position(solid).map(|k| j + k))));
            }
            AtomKind::End(b) => {
                open.retain(|&o| o != b);
                parts.push((j, false, near(slice[..j].iter().rposition(solid))));
            }
            AtomKind::Out(_) => parts.push((j, false, near(slice[..j].iter().rposition(solid)))),
            AtomKind::Br => {}
        }
    }
    let levels: Vec<u8> = parts.iter().map(|p| p.2).collect();
    let mut x = 0.0f32;
    let mut spans: Vec<(usize, f32, f32, bool, bool)> = row.touched.iter().map(|&b| (b, f32::INFINITY, f32::NEG_INFINITY, false, false)).collect();
    for k in visual_order(&levels) {
        let (j, space, _) = parts[k];
        let a = &slice[j];
        let w = if space { a.sp } else { a.w };
        let (mut x0, mut x1) = (x, x + w);
        match a.kind {
            AtomKind::Text { item, s, e, .. } if !space => row.pieces.push(Piece::Text { item, s, e, x, base: 0.0, owner: a.owner }),
            AtomKind::Text { .. } => row.gaps.push(x + w),
            AtomKind::Atomic(n) => row.atomics.push((n, x + ars[n].ml)),
            AtomKind::Out(n) => row.pieces.push(Piece::Out { k: n, x, y: 0.0 }),
            // the margin stays outside the box
            AtomKind::Start(b) | AtomKind::End(b) => {
                let (m, start) = if matches!(a.kind, AtomKind::Start(_)) { (d.boxes[b].ml, true) } else { (d.boxes[b].mr, false) };
                if start != (parts[k].2 % 2 == 1) { x0 += m } else { x1 -= m }
                for sp in spans.iter_mut().filter(|sp| sp.0 == b) {
                    if start { sp.3 = true } else { sp.4 = true }
                }
            }
            AtomKind::Br => {}
        }
        let mut o = a.owner;
        while let Some(b) = o {
            for sp in spans.iter_mut().filter(|sp| sp.0 == b) {
                (sp.1, sp.2) = (sp.1.min(x0), sp.2.max(x1));
            }
            o = d.boxes[b].parent;
        }
        x += w;
    }
    for (bx, x0, x1, first, last) in spans.into_iter().filter(|sp| sp.1 <= sp.2) {
        row.pieces.push(Piece::Frag { bx, x0, x1, base: 0.0, first, last });
    }
    row.w = x;
    row
}

fn lay_lines(cx: &mut Cx, idx: usize, width: Option<f32>) -> Rc<Lay> {
    let key = width_key(width);
    if let Some((k, l)) = &cx.ifc[&idx].cache {
        if *k == key {
            return l.clone();
        }
    }
    let mut d = cx.ifc.remove(&idx).expect("ifc");
    let ars: Vec<AR> = d.atomics.iter().map(|a| atomic_size(cx, a.root, width)).collect();
    for b in d.boxes.iter_mut().filter(|b| b.has_percentages()) {
        b.fit(width.unwrap_or(0.0));
    }
    let mut atoms = d.atoms.clone();
    for a in atoms.iter_mut() {
        match a.kind {
            AtomKind::Atomic(k) => a.w = ars[k].w + ars[k].ml + ars[k].mr,
            AtomKind::Start(b) => a.w = d.boxes[b].left(),
            AtomKind::End(b) => a.w = d.boxes[b].right(),
            _ => {}
        }
    }
    if let Some(w) = width {
        atoms = split_long(atoms, w, |i| {
            let TextItem { text, pos, style: s, .. } = &d.items[i];
            ((s.overflow_wrap_break || s.word_break == WordBreak::BreakWord) && s.white_space.wraps()).then_some((text.as_str(), pos.as_slice()))
        });
    }
    let mut lay = Lay::default();
    // Lines beside floats come from the float pass, indented ones from the text-indent pass, the rest from greedy breaking.
    #[allow(unused_mut)]
    let mut special: Option<Vec<(usize, usize)>> = None;
    #[cfg(feature = "float")]
    let fslots = floatlay::slots(cx, idx, width, &atoms, &ars, &d); // float:
    #[cfg(feature = "float")]
    if let Some(s) = &fslots {
        special = Some(s.iter().map(|l| (l.start, l.end)).collect()); // float:
    }
    #[cfg(feature = "text-extra")]
    let mut line_offs: Vec<f32> = vec![];
    #[cfg(feature = "text-extra")]
    if let (None, Some(t)) = (&special, d.tx2.as_deref().filter(|t| t.indent != (0.0, 0.0))) {
        let (r, o) = indent_ranges(&atoms, width, t); // text-extra: text-indent
        (special, line_offs) = (Some(r), o);
    }
    // At width 0 the layout only asks for the narrowest size: fitting rules do not apply yet.
    let room = width.filter(|&w| w > 0.0);
    let mut ranges = special.unwrap_or_else(|| match room {
        Some(w) if d.fit.balance && d.fit.lines.is_none() => balance_lines(&atoms, w),
        _ => break_lines(&atoms, width),
    });
    let kept = d.fit.lines.filter(|&n| ranges.len() > n && width != Some(0.0)).map(|n| n.max(1));
    if let Some(n) = kept {
        ranges.truncate(n);
    }
    let mut open: Vec<usize> = vec![];
    let mut y = 0.0f32;
    for (li, (ls, le)) in ranges.into_iter().enumerate() {
        #[cfg(feature = "float")]
        if let Some(s) = fslots.as_ref().and_then(|s| s.get(li)) {
            y = y.max(s.y); // float: line pushed below a float
        }
        let slice = &atoms[ls..le];
        let reach = open.clone();
        let mut row = place_row(&d, slice, &ars, &mut open, None);
        // Heights count everything on the line, also what the ellipsis hides.
        let mut touched = std::mem::take(&mut row.touched);
        let on_line = row.atomics.clone();
        let cut = d.fit.dots.zip(room).filter(|&(_, w)| kept == Some(li + 1) || (d.fit.ellipsis && row.w > w + 0.01));
        if let Some((item, w)) = cut {
            open = reach;
            let dots = d.items[item].pos[d.items[item].text.len()];
            row = place_row(&d, slice, &ars, &mut open, Some((item, w - dots)));
        }
        let Row { mut pieces, mut atomics, w: line_w, gaps, .. } = row;
        // vertical pass
        let strut = d.strut;
        let (mut top, mut bot) = (strut.top_ext, strut.bot_ext);
        touched.sort_unstable();
        touched.dedup();
        // A box with `vertical-align: top | bottom` is laid out on its own first, with everything in it, and then moved to
        // that edge of the line: (box, mode, extent above and below its baseline).
        let edge_of = |mut o: Option<usize>| loop {
            match o {
                Some(b) if d.boxes[b].mode == 0 => o = d.boxes[b].parent,
                o => return o,
            }
        };
        let mut apart: Vec<(usize, u8, f32, f32)> = vec![];
        let mut aligned: Vec<(u8, f32)> = vec![];
        for &b in &touched {
            let ib = &d.boxes[b];
            match edge_of(Some(b)) {
                None => {
                    top = top.max(ib.shift + ib.mt.top_ext);
                    bot = bot.max(ib.mt.bot_ext - ib.shift);
                }
                Some(e) => {
                    let up = ib.shift - d.boxes[e].shift;
                    let (t, b) = (up + ib.mt.top_ext, ib.mt.bot_ext - up);
                    match apart.iter_mut().find(|a| a.0 == e) {
                        Some(a) => (a.2, a.3) = (a.2.max(t), a.3.max(b)),
                        None => apart.push((e, d.boxes[e].mode, t, b)),
                    }
                }
            }
        }
        let mut at_shift: HashMap<usize, (f32, u8)> = HashMap::new();
        for &(k, _) in &on_line {
            let (ar, a) = (ars[k], &d.atomics[k]);
            let (parent, base_shift) = a.owner.map_or((strut, 0.0), |o| (d.boxes[o].mt, d.boxes[o].shift));
            let own = Mt { asc: 0.0, desc: 0.0, lh: ar.h + ar.mt + ar.mb, size: parent.size, top_ext: ar.mt + ar.base, bot_ext: ar.h - ar.base + ar.mb };
            let (delta, mode) = match a.va {
                VA::Pct(p) => (a.lh * p / 100.0, 0),
                va => va_delta(va, &own, &parent),
            };
            let sh = base_shift + delta;
            at_shift.insert(k, (sh, mode));
            match edge_of(a.owner) {
                _ if mode != 0 => aligned.push((mode, own.lh)),
                None => {
                    top = top.max(sh + own.top_ext);
                    bot = bot.max(own.bot_ext - sh);
                }
                Some(e) => {
                    let up = sh - d.boxes[e].shift;
                    if let Some(a) = apart.iter_mut().find(|a| a.0 == e) {
                        (a.2, a.3) = (a.2.max(up + own.top_ext), a.3.max(own.bot_ext - up));
                    }
                }
            }
        }
        aligned.extend(apart.iter().map(|a| (a.1, a.2 + a.3)));
        for (mode, h) in aligned {
            if h > top + bot {
                if mode == 1 {
                    bot = h - top;
                } else {
                    top = h - bot;
                }
            }
        }
        let line_h = if d.hollow { 0.0 } else { top + bot };
        let base = y + top;
        // How far such a box moves down from where its baseline would otherwise be.
        let to_edge = |o: Option<usize>| {
            let Some(&(e, mode, t, b)) = edge_of(o).and_then(|e| apart.iter().find(|a| a.0 == e)) else { return 0.0 };
            let at = if mode == 1 { y + t } else { y + line_h - b };
            at - (base - d.boxes[e].shift)
        };
        #[cfg(feature = "text-extra")]
        let ind = line_offs.get(li).copied().unwrap_or(0.0);
        #[cfg(feature = "text-extra")]
        let width = width.map(|w| (w - ind).max(0.0));
        let start = if d.rtl { TextAlign::Right } else { TextAlign::Left };
        let eff_align = {
            let last_line = le >= atoms.len() || slice.iter().rev().find(|a| !matches!(a.kind, AtomKind::End(_))).is_some_and(|a| a.kind == AtomKind::Br);
            let last = if d.align == TextAlign::Justify { start } else { d.align };
            #[cfg(feature = "text-extra")]
            let last = d.tx2.as_deref().and_then(|t| t.align_last).unwrap_or(last); // text-extra: text-align-last
            if last_line { last } else { d.align }
        };
        let line_w = {
            // text-align: justify spreads the free space over the inter-word gaps (not the last line, not before a <br>)
            match width {
                Some(w) if eff_align == TextAlign::Justify && !gaps.is_empty() && line_w < w && cut.is_none() => {
                    let per = (w - line_w) / gaps.len() as f32;
                    let sh = |p: f32| per * gaps.iter().filter(|&&g| g <= p + 0.01).count() as f32;
                    for p in pieces.iter_mut() {
                        match p {
                            Piece::Text { x, .. } | Piece::Hyphen { x, .. } | Piece::Out { x, .. } => *x += sh(*x),
                            Piece::Frag { x0, x1, .. } => {
                                *x1 += sh(*x1);
                                *x0 += sh(*x0);
                            }
                            _ => {}
                        }
                    }
                    for a in atomics.iter_mut() {
                        a.1 += sh(a.1);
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
        let off = match fslots.as_ref().and_then(|s| s.get(li)) {
            Some(s) => s.x + crate::float::align_off(d.align, s.w, line_w), // float:
            None => off,
        };
        #[cfg(feature = "text-extra")]
        let off = off + ind;
        for p in pieces.iter_mut() {
            match p {
                Piece::Text { x, base: b, owner, .. } | Piece::Hyphen { x, base: b, owner, .. } => {
                    *x += off;
                    *b = base - owner.map(|o| d.boxes[o].shift).unwrap_or(0.0) + to_edge(*owner);
                }
                Piece::Frag { bx, x0, x1, base: b, .. } => {
                    *x0 += off;
                    *x1 += off;
                    *b = base + to_edge(Some(*bx));
                }
                Piece::Out { x, y: oy, .. } => {
                    *x += off;
                    *oy = y;
                }
                Piece::Atomic { .. } => {}
            }
        }
        for &mut (k, ax) in atomics.iter_mut() {
            let ar = ars[k];
            let (sh, mode) = at_shift[&k];
            let ay = match mode {
                1 => y + ar.mt,
                2 => y + line_h - ar.mb - ar.h,
                _ => base - sh - ar.base + to_edge(d.atomics[k].owner), // `sh` already counts from the line's own baseline
            };
            pieces.push(Piece::Atomic { k, x: ax + off, y: ay });
        }
        lay.pieces.extend(pieces);
        lay.ends.push(lay.pieces.len());
        lay.width = lay.width.max(line_w);
        if !d.hollow {
            lay.first_base = lay.first_base.or(Some(base));
            lay.last_base = Some(base);
        }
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
    let w = cx.b.boxes[idx].line_width();
    let lay = lay_lines(cx, idx, Some(w));
    let mut d = cx.ifc.remove(&idx).expect("ifc");
    // merge adjacent text pieces
    let mut merged: Vec<(usize, Piece)> = vec![]; // with the number of its line
    for (k, p) in lay.pieces.iter().enumerate() {
        if let (Some((_, Piece::Text { item: pi, s: ps, e: pe, x: px, base: pb, owner: po })), Piece::Text { item, s, e, x, base, owner }) = (merged.last_mut(), p) {
            let contiguous = ((*px + d.items[*pi].pos[*pe] - d.items[*pi].pos[*ps]) - *x).abs() < 0.05; // justified gaps break a run
            if *pi == *item && *pe == *s && *pb == *base && *po == *owner && contiguous {
                *pe = *e;
                continue;
            }
        }
        merged.push((lay.ends.partition_point(|&end| end <= k), p.clone()));
    }
    let within = |mut o: Option<usize>, b: usize| {
        while let Some(i) = o {
            if i == b {
                return true;
            }
            o = d.boxes[i].parent;
        }
        false
    };
    // The part of an inline box on one line.
    struct Part {
        row: usize,
        bx: usize,
        /// Horizontal extent and baseline before any `position:relative` offset.
        line: (f32, f32, f32),
        /// Border box: left, top, right, bottom.
        area: [f32; 4],
        borders: [f32; 4],
        first: bool,
        last: bool,
        /// Length of the parts on the lines before.
        before: f32,
    }
    let mut parts: Vec<Part> = vec![];
    // An inline box that wraps is one long box cut into lines: the length of all its parts.
    let mut lengths: HashMap<usize, f32> = HashMap::new();
    let mut areas: HashMap<usize, [f32; 4]> = HashMap::new(); // padding boxes, for out-of-flow children
    let mut bounds: std::collections::BTreeMap<usize, [f32; 4]> = Default::default(); // of the boxes that are painted as a group
    for (row, p) in merged.iter() {
        let (row, &Piece::Frag { bx, x0, x1, base, first, last }) = (*row, p) else { continue };
        let ib = &d.boxes[bx];
        let mut bw = ib.style.border_width;
        if !first {
            bw[3] = 0.0;
        }
        if !last {
            bw[1] = 0.0;
        }
        let (left, w) = (x0 + ib.offset.0, (x1 - x0).max(0.0));
        let top = base + ib.offset.1 - ib.shift - ib.mt.asc - ib.pt - ib.bt;
        let area = [left, top, left + w, top + ib.mt.asc + ib.mt.desc + ib.pt + ib.pb + ib.bt + ib.bb];
        let pad = [area[0] + bw[3], area[1] + bw[0], area[2] - bw[1], area[3] - bw[2]];
        areas.entry(bx).and_modify(|a| *a = [a[0], a[1], pad[2], pad[3]]).or_insert(pad);
        if super::grouped(&ib.style) {
            bounds.entry(bx).and_modify(|a| *a = [a[0].min(area[0]), a[1].min(area[1]), a[2].max(area[2]), a[3].max(area[3])]).or_insert(area);
        }
        let length = lengths.entry(bx).or_default();
        parts.push(Part { row, bx, line: (x0, x1, base), area, borders: bw, first, last, before: *length });
        *length += w;
    }
    // Everything inside a box with `opacity`, `filter` and the like, on all of its lines, goes into one box that has the effect.
    let mut groups: HashMap<usize, usize> = HashMap::new();
    let mut at: HashMap<usize, (f32, f32)> = HashMap::new(); // where boxes that hold others stand in the line box
    for (bx, [x0, y0, x1, y1]) in bounds {
        let s = &d.boxes[bx].style;
        let mut st = Style::inherit_from(s);
        (st.opacity, st.fx, st.mix_blend, st.isolate) = (s.opacity, s.fx.clone(), s.mix_blend, s.isolate);
        (st.position, st.z_index) = (s.position, s.z_index);
        crate::borders::ext(&mut st).stacking = true;
        let c = cx.b.piece(st, BoxKind::Container, "#group");
        let b = &mut cx.b.boxes[c];
        (b.x, b.y, b.w, b.h) = (x0, y0, x1 - x0, y1 - y0);
        at.insert(c, (x0, y0));
        groups.insert(bx, c);
    }
    let home = |mut o: Option<usize>| loop {
        match o {
            Some(b) if groups.contains_key(&b) => return Some(groups[&b]),
            Some(b) => o = d.boxes[b].parent,
            None => return None,
        }
    };
    // Boxes with their place in painting order (line by line, and in a line as in the document) and the box each one goes
    // into (none: the line box itself). All positions are relative to the line box until the end.
    let mut placed: Vec<([usize; 3], usize, Option<usize>)> = vec![];
    let mut clipped: Vec<(usize, usize, (f32, f32, f32))> = vec![]; // `background-clip:text`: (inline box, box, extent and baseline)
    for Part { row, bx, line, area: [x0, y0, x1, y1], borders, first, last, before } in parts {
        let s = &d.boxes[bx].style;
        let outlined = s.ext.as_ref().is_some_and(|e| e.outline_style != BorderStyle::None);
        if s.background_color.a <= 0.0 && s.bg_images.is_empty() && !s.border_width.iter().any(|&b| b > 0.0) && s.box_shadow.is_empty() && !outlined {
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
        st.z_index = None;
        if super::grouped(s) {
            (st.opacity, st.fx, st.mix_blend, st.isolate) = (1.0, None, tiny_skia::BlendMode::SourceOver, false);
        }
        if st.ext.is_some() {
            crate::borders::ext(&mut st).stacking = false;
        }
        st.border_width = borders;
        let none = (Len::Px(0.0), Len::Px(0.0));
        if !first {
            (st.radius[0], st.radius[3]) = (none, none);
        }
        if !last {
            (st.radius[1], st.radius[2]) = (none, none);
        }
        let (n, total) = (st.bg_images.len(), lengths[&bx]);
        if total > x1 - x0 + 0.01 && n > 0 && st.bg_sizes.iter().all(|z| *z == BgSize::Auto) {
            st.bg_sizes = vec![BgSize::Explicit(Len::Px(total), Len::Pct(100.0)); n];
            st.bg_positions = vec![(Len::Px(-before), Len::Px(0.0)); n];
            st.bg_repeats = vec![(false, false); n];
        }
        let c = cx.b.piece(st, BoxKind::Container, "#inline");
        let b = &mut cx.b.boxes[c];
        (b.x, b.y, b.w, b.h, b.border) = (x0, y0, x1 - x0, y1 - y0, borders);
        placed.push(([row, d.boxes[bx].ord, 0], c, home(Some(bx))));
        if s.bg_ext.iter().any(|e| e.clip == crate::bgclip::BgBox::Text) {
            clipped.push((bx, c, line));
            at.insert(c, (x0, y0));
        }
    }
    let mut outs: Vec<(usize, Option<usize>)> = vec![];
    let moved = |o: Option<usize>| o.map_or((0.0, 0.0), |o| d.boxes[o].offset);
    for (row, p) in merged {
        match p {
            Piece::Frag { .. } => {}
            Piece::Hyphen { item, x, base, owner } => {
                let it = &d.items[item];
                let mut block = TextBlock::new(vec![Run { text: "-".into(), style: it.run.clone() }], TextAlign::Left, WrapMode::None, None, false, it.run.size, it.run.line_height);
                let (w, h) = block.layout(cx.b.eng, None);
                let bo = block.lines().first().map(|l| l.baseline).unwrap_or(0.0);
                let (dx, dy) = moved(owner);
                let c = cx.b.piece(Style::inherit_from(&it.style), BoxKind::Text(block), "#text");
                let b = &mut cx.b.boxes[c];
                (b.x, b.y, b.w, b.h) = (x + dx, base.round() - bo + dy, w.ceil() + 2.0, h);
                placed.push(([row, it.ord, usize::MAX], c, home(owner)));
            }
            Piece::Text { item, s, e, x, base, owner } => {
                let it = &d.items[item];
                let text = it.text[s..e].to_string();
                if text.is_empty() || it.run.size <= 0.0 {
                    continue;
                }
                let fw = it.pos[e] - it.pos[s];
                let rtl = has_rtl(&text);
                let mut block = TextBlock::new(vec![Run { text, style: it.run.clone() }], TextAlign::Left, WrapMode::None, None, false, it.run.size, it.run.line_height);
                block.keep_spaces = true; // the line has already dropped the ones that go
                let bw = fw.ceil() + 2.0;
                let (_, fh) = block.layout(cx.b.eng, rtl.then_some(bw));
                let bo = block.lines().first().map(|l| l.baseline).unwrap_or(0.0);
                // The painter sets right-to-left text against the right edge of its box.
                let x = if rtl { x - block.lines().first().map_or(0.0, |l| l.glyphs.iter().map(|g| g.x - l.x_shift).fold(f32::INFINITY, f32::min).clamp(0.0, bw)) } else { x };
                let (dx, dy) = moved(owner);
                let c = cx.b.piece(Style::inherit_from(&it.style), BoxKind::Text(block), "#text");
                let b = &mut cx.b.boxes[c];
                (b.x, b.y, b.w, b.h) = (x + dx, base.round() - bo + dy, bw, fh);
                // Text that a background is clipped to goes into that background.
                let line = base + owner.map_or(0.0, |o| d.boxes[o].shift);
                let behind = clipped.iter().rev().find(|(ib, _, (x0, x1, at))| (at - line).abs() < 0.01 && x >= x0 - 0.01 && x < *x1 && within(owner, *ib));
                placed.push(([row, it.ord, s], c, behind.map(|f| f.1).or_else(|| home(owner))));
            }
            Piece::Atomic { k, x, y } => {
                let AtomBox { ord, root, owner, .. } = d.atomics[k];
                atomic_finish(cx, root, Some(w));
                let around = cx.detached.get(&root).and_then(|d| d.around);
                let (dx, dy) = moved(owner);
                let b = &mut cx.b.boxes[root];
                let (rx, ry) = rel_offset(&b.style, Some(w), around);
                (b.x, b.y) = (x + dx + rx, y + dy + ry);
                placed.push(([row, ord, 0], root, home(owner)));
            }
            Piece::Out { k, x, y } => {
                let (stand_in, ib) = d.outs[k];
                let (dx, dy) = d.boxes[ib].offset;
                if let Some(&area) = areas.get(&ib) {
                    place_out(cx, stand_in, area, (x + dx, y + dy));
                    outs.push((stand_in, home(Some(ib))));
                }
            }
        }
    }
    placed.sort_by_key(|p| p.0);
    let mut inner: Vec<(usize, usize)> = groups.iter().map(|(&bx, &c)| (bx, c)).collect();
    inner.sort_unstable();
    let inner = inner.into_iter().map(|(bx, c)| (c, home(d.boxes[bx].parent)));
    let mut kids = vec![];
    for (c, into) in placed.into_iter().map(|p| (p.1, p.2)).chain(inner).chain(outs) {
        let Some(p) = into else {
            kids.push(c);
            continue;
        };
        let (px, py) = at[&p];
        let b = &mut cx.b.boxes[c];
        (b.x, b.y) = (b.x - px, b.y - py);
        cx.b.boxes[p].children.push(c);
    }
    cx.b.boxes[idx].children = kids;
    d.cache = Some((width_key(Some(w)), lay));
    cx.ifc.insert(idx, d);
}

/// Boxes in a line that are positioned, stacked or seen in 3D take part in the painting of the block around the line, not of
/// the line, so they move up into that block once the layout is done.
pub(crate) fn lift(boxes: &mut [LBox], i: usize) {
    // An out-of-flow box stands in one of the size of its containing block, which draws nothing itself.
    fn unwrap(boxes: &mut [LBox], k: usize) -> Option<usize> {
        if boxes[k].tag != "#out" {
            return Some(k);
        }
        let c = *boxes[k].children.first()?;
        let (x, y) = (boxes[k].x, boxes[k].y);
        (boxes[c].x, boxes[c].y) = (boxes[c].x + x, boxes[c].y + y);
        Some(c)
    }
    if boxes[i].tag == "#group" {
        let kids = std::mem::take(&mut boxes[i].children);
        boxes[i].children = kids.into_iter().filter_map(|k| unwrap(boxes, k)).collect();
    }
    let kids = boxes[i].children.clone();
    for &c in &kids {
        lift(boxes, c);
    }
    if !kids.iter().any(|&c| matches!(boxes[c].kind, BoxKind::Lines(_))) {
        return;
    }
    let deep = boxes[i].style.ext.as_ref().is_some_and(|e| e.t3.perspective.is_some() || e.t3.preserve3d);
    let mut out = Vec::with_capacity(kids.len());
    for c in kids {
        out.push(c);
        if !matches!(boxes[c].kind, BoxKind::Lines(_)) {
            continue;
        }
        let (x, y) = (boxes[c].x, boxes[c].y);
        let mut stay = vec![];
        for k in std::mem::take(&mut boxes[c].children) {
            let s = &boxes[k].style;
            let own = !boxes[k].tag.starts_with('#') || boxes[k].tag == "#group";
            if boxes[k].tag == "#out" || (own && (deep || s.is_positioned() || s.z_index.is_some() || crate::borders::forms_stacking_context(s))) {
                let Some(k) = unwrap(boxes, k) else { continue };
                (boxes[k].x, boxes[k].y) = (boxes[k].x + x, boxes[k].y + y);
                out.push(k);
            } else {
                stay.push(k);
            }
        }
        boxes[c].children = stay;
    }
    boxes[i].children = out;
}

/// Boxes in a line may start at any fraction of a pixel. As in a browser their edges are painted on whole device pixels
/// (`k` per CSS pixel), and so are the baselines of their text, while the text keeps its exact horizontal place.
/// `at` / `drawn`: where the parent really is / where it is painted.
pub(crate) fn snap(boxes: &mut [LBox], i: usize, at: (f32, f32), drawn: (f32, f32), in_line: bool, k: f32) {
    let r = |v: f32| (v * k).round() / k;
    let b = &mut boxes[i];
    let (x, y) = (at.0 + b.x, at.1 + b.y);
    let mut to = (x, y);
    if in_line {
        if let BoxKind::Text(t) = &b.kind {
            let base = t.lines().first().map_or(0.0, |l| l.baseline);
            to.1 = r(y + base) - base;
        } else {
            to = (r(x), r(y));
            (b.w, b.h) = (r(x + b.w) - to.0, r(y + b.h) - to.1);
        }
        (b.x, b.y) = (to.0 - drawn.0, to.1 - drawn.1);
    }
    let in_line = in_line || matches!(b.kind, BoxKind::Lines(_));
    for c in b.children.clone() {
        snap(boxes, c, (x, y), to, in_line, k);
    }
}

/// Lays out an out-of-flow box against the padding box (x0, y0, x1, y1) of the inline box that contains it. `at` is where it
/// would have stood in the line, used on an axis without insets.
fn place_out(cx: &mut Cx, stand_in: usize, [x0, y0, x1, y1]: [f32; 4], at: (f32, f32)) {
    let Some(mut det) = cx.detached.remove(&stand_in) else { return };
    let (w, h) = ((x1 - x0).max(0.0), (y1 - y0).max(0.0));
    let mut st = det.orig.clone();
    st.size = Size { width: taffy::Dimension::length(w), height: taffy::Dimension::length(h) };
    let _ = det.tree.set_style(det.node, st);
    run_tree(cx, &mut det.tree, det.node, Size { width: AvailableSpace::Definite(w), height: AvailableSpace::Definite(h) });
    read_members(cx, &det.tree, &det.members);
    finalize_members(cx, &det.members);
    let b = &mut cx.b.boxes[stand_in];
    (b.x, b.y) = (x0, y0);
    if let Some(&c) = cx.b.boxes[stand_in].children.first() {
        let b = &mut cx.b.boxes[c];
        let auto = |a: Len, z: Len| a == Len::Auto && z == Len::Auto;
        if auto(b.style.inset[3], b.style.inset[1]) {
            b.x = at.0 - x0 + px(b.style.margin[3]);
        }
        if auto(b.style.inset[0], b.style.inset[2]) {
            b.y = at.1 - y0 + px(b.style.margin[0]);
        }
    }
    cx.detached.insert(stand_in, det);
}

fn add_markers(lis: Vec<(usize, NodeId)>, cx: &mut Cx) {
    for (bi, id) in lis {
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
        let Some(fb) = baseline(cx, bi, false) else { continue };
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
                            if dom.tag(sib).is_some() && disp(sib) == SD::ListItem {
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
    let b = Builder::new(dom, styles, eng);
    let mut sd = Sd { b, members: vec![vec![]], lis: vec![], #[cfg(feature = "float")] fl: floatlay::doc_has_floats(styles) };
    sd.b.levels = super::flow_levels(dom, styles);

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
    let ifc = std::mem::take(&mut sd.b.ifc);
    let detached = std::mem::take(&mut sd.b.detached);
    #[cfg(feature = "float")]
    let fl = sd.fl;
    let mut cx = Cx { b: &mut sd.b, ifc, detached, laid: HashMap::new(), measuring: false, #[cfg(feature = "float")] flt: floatlay::new_map(), #[cfg(feature = "float")] has_floats: fl };
    let avail = Size { width: AvailableSpace::Definite(opts.width), height: opts.height.map(AvailableSpace::Definite).unwrap_or(AvailableSpace::MaxContent) };
    run_tree(&mut cx, &mut top, root_node, avail);
    #[cfg(feature = "float")]
    floatlay::settle(&mut cx, &mut top, root, root_node, avail, &members); // float:
    read_members(&mut cx, &top, &members);
    #[cfg(feature = "multicol")]
    let base = cx.b.boxes.len();
    finalize_members(&mut cx, &members);
    #[cfg(feature = "multicol")]
    {
        // multicol: column widths, break positions and heights (re-runs layout)
        let mut host = McHost { cx: &mut cx, top: &mut top, root: root_node, avail, members: &members, base };
        crate::multicol::layout_passes(&mut host);
    }
    let lis = std::mem::take(&mut sd.lis);
    add_markers(lis, &mut cx);
    #[cfg(feature = "multicol")]
    crate::multicol::slice_all(&mut cx.b.boxes); // multicol: split the flows into columns
    let boxes = std::mem::take(&mut cx.b.boxes);
    (boxes, root)
}

/// Lays out a default-mode box tree that contains inline formatting contexts.
pub(super) fn layout_with_lines(b: &mut Builder, root: usize, avail: Size<AvailableSpace>) {
    let members: Vec<usize> = (0..b.boxes.len()).filter(|i| !b.owned.contains(i)).collect();
    let root_node = b.boxes[root].node;
    let mut top = std::mem::replace(&mut b.tree, TaffyTree::new());
    let (ifc, detached) = (std::mem::take(&mut b.ifc), std::mem::take(&mut b.detached));
    let mut cx = Cx { b, ifc, detached, laid: HashMap::new(), measuring: false, #[cfg(feature = "float")] flt: floatlay::new_map(), #[cfg(feature = "float")] has_floats: false };
    run_tree(&mut cx, &mut top, root_node, avail);
    read_members(&mut cx, &top, &members);
    #[cfg(feature = "multicol")]
    let base = cx.b.boxes.len();
    finalize_members(&mut cx, &members);
    #[cfg(feature = "multicol")]
    {
        // multicol: column widths, break positions and heights, then slice the flows into columns
        crate::multicol::layout_passes(&mut McHost { cx: &mut cx, top: &mut top, root: root_node, avail, members: &members, base });
        crate::multicol::slice_all(&mut cx.b.boxes);
    }
}

// multicol: host for the column passes (re-runs layout and refreshes the line boxes of every IFC)
#[cfg(feature = "multicol")]
struct McHost<'a, 'b, 'c> {
    cx: &'a mut Cx<'b, 'c>,
    top: &'a mut TaffyTree<usize>,
    root: TNode,
    avail: Size<AvailableSpace>,
    members: &'a [usize],
    /// Number of boxes before the lines got theirs.
    base: usize,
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
        // The lines get new boxes. Some lines may not be set again: those of a box that an ellipsis hides now.
        self.cx.b.boxes.truncate(self.base);
        self.cx.b.boxes.iter_mut().filter(|b| matches!(b.kind, BoxKind::Lines(_))).for_each(|b| b.children.clear());
        self.cx.laid.values_mut().for_each(|l| l.done = None);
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
        let o = if first != tx.hanging { ind } else { 0.0 };
        let lines = break_lines(&atoms[pos..], width.map(|w| (w - o).max(1.0)));
        let (from, alone) = (pos, first);
        for &(s, e) in lines.iter().chain(lines.is_empty().then_some(&(0, 0))) {
            out.push((from + s, from + e));
            offs.push(o);
            pos = from + e;
            first = tx.each_line && e > 0 && atoms[pos - 1].kind == AtomKind::Br;
            // The first line has a width of its own; all lines after it share one.
            if alone || first {
                break;
            }
        }
        if pos == from {
            break;
        }
    }
    (out, offs)
}
