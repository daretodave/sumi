//! DOM + computed styles -> box tree -> Taffy layout (with a text/image measure callback).

use crate::css::{Len, Rgba};
use crate::html::{Dom, NodeId, NodeKind};
use crate::img::{self, Decoded};
use crate::style::*;
use crate::text::{Run, RunStyle, TextBlock, TextEngine, WrapMode};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use taffy::{
    AvailableSpace, BoxSizing, Dimension, LengthPercentage, LengthPercentageAuto, NodeId as TNode, Overflow, Point,
    Rect, Size, TaffyTree,
};

pub enum BoxKind {
    Container,
    Text(TextBlock),
    Image(Option<Rc<Decoded>>),
    /// svg: inline `<svg>` or `<img>` pointing at an SVG data URI.
    Svg(Rc<crate::svg::SvgDoc>),
    /// Inline content set in line boxes: its plain text. What is drawn are its children (see `standards`).
    Lines(Rc<str>),
}

pub struct LBox {
    pub style: Rc<Style>,
    pub kind: BoxKind,
    pub children: Vec<usize>,
    pub tag: String,
    pub node: TNode,
    // Layout results, relative to the parent's border box.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Width before it was rounded to whole pixels: what the text inside was measured with.
    pub exact_w: f32,
    /// Resolved border widths (top, right, bottom, left).
    pub border: [f32; 4],
    /// Resolved padding (top, right, bottom, left).
    pub padding: [f32; 4],
}

pub struct LayoutTree {
    pub boxes: Vec<LBox>,
    pub root: usize,
    pub width: f32,
    pub height: f32,
    /// Some content is set in line boxes, which may stand at fractions of a pixel.
    pub lines: bool,
}

/// How an element takes part in its parent's flow. Both modes sort every element into one of these (see `levels`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    /// Makes no box: `display:none`, `<head>` and friends, `display:contents` (its children take its place).
    Skip,
    /// Out of flow: `position:absolute` / `fixed`.
    Abs,
    Block,
    /// An inline box: its content flows with the text around it.
    Inline,
    /// One unbreakable box that sits in a line of text (`inline-block`, `inline-flex`, an inline image, a form control).
    Atomic,
    Br,
}

/// Elements that are one box on the outside even with `display:inline`.
pub(crate) fn is_replaced(tag: &str) -> bool {
    matches!(tag, "img" | "svg" | "input" | "button" | "select" | "textarea" | "progress" | "meter")
}

/// Sorts every node. `own` judges an element by itself; an inline box that holds block-level content anywhere below is
/// then turned into a block. Children come first, so each node is looked at once however deep the nesting is.
pub(crate) fn levels(dom: &Dom, own: impl Fn(NodeId) -> Level, contents: impl Fn(NodeId) -> bool) -> Vec<Level> {
    let mut out = vec![Level::Skip; dom.nodes.len()];
    fn holds_block(dom: &Dom, id: NodeId, out: &[Level], contents: &dyn Fn(NodeId) -> bool) -> bool {
        dom.nodes[id].children.iter().any(|&c| out[c] == Level::Block || (out[c] == Level::Skip && contents(c) && holds_block(dom, c, out, contents)))
    }
    fn walk(dom: &Dom, id: NodeId, out: &mut [Level], own: &dyn Fn(NodeId) -> Level, contents: &dyn Fn(NodeId) -> bool) {
        for &c in &dom.nodes[id].children {
            walk(dom, c, out, own, contents);
        }
        out[id] = match own(id) {
            Level::Inline if holds_block(dom, id, out, contents) => Level::Block,
            l => l,
        };
    }
    walk(dom, 0, &mut out, &own, &contents);
    out
}

// flow: line boxes (inline formatting) and standards mode (browser block layout) live in these child modules.
#[path = "inline.rs"]
pub mod inline;
#[path = "standards.rs"]
pub mod standards;
#[cfg(feature = "table")]
#[path = "table.rs"]
pub mod table; // table: tables (display: table*)

pub(crate) const SKIP_TAGS: &[&str] = &["head", "script", "style", "title", "meta", "link", "template", "noscript", "base"];

pub struct BuildOptions {
    pub width: f32,
    pub height: Option<f32>,
    pub background: Option<Rgba>,
}

struct Builder<'a> {
    dom: &'a Dom,
    styles: &'a [Option<Rc<Style>>],
    eng: &'a mut TextEngine,
    tree: TaffyTree<usize>,
    boxes: Vec<LBox>,
    images: HashMap<String, Option<Rc<Decoded>>>,
    /// Flow level of every DOM node.
    levels: Vec<Level>,
    /// Inline formatting contexts by box index (see `standards`).
    ifc: HashMap<usize, standards::IfcData>,
    /// Boxes laid out in a Taffy tree of their own: atomic inlines and out-of-flow boxes inside a line.
    detached: HashMap<usize, standards::Detached>,
    /// Boxes that belong to such a private tree (or a table cell's), not to the main one.
    owned: HashSet<usize>,
    /// Out-of-flow elements met inside inline content whose containing block is the block around it.
    hoisted: Vec<NodeId>,
    /// The private trees being built right now, outermost first: true for a box that stands in a line, false for table cells.
    own: Vec<bool>,
    /// Height of the canvas, if set.
    view_h: Option<f32>,
    /// Something in the document is aligned to the baselines of its text.
    baselines: bool,
}

fn dim(l: Len) -> Dimension {
    match l {
        Len::Auto => Dimension::auto(),
        Len::Px(p) => Dimension::length(p),
        Len::Pct(p) => Dimension::percent(p / 100.0),
    }
}
fn lpa(l: Len) -> LengthPercentageAuto {
    match l {
        Len::Auto => LengthPercentageAuto::auto(),
        Len::Px(p) => LengthPercentageAuto::length(p),
        Len::Pct(p) => LengthPercentageAuto::percent(p / 100.0),
    }
}
fn lp(l: Len) -> LengthPercentage {
    match l {
        Len::Auto => LengthPercentage::length(0.0),
        Len::Px(p) => LengthPercentage::length(p),
        Len::Pct(p) => LengthPercentage::percent(p / 100.0),
    }
}

/// Natural width and height of a box that is neither text nor an image but draws itself: a native check box or radio button.
#[cfg(feature = "forms")]
fn natural_size(s: &Style) -> Option<f32> {
    s.native.map(|n| n.size)
}
#[cfg(not(feature = "forms"))]
fn natural_size(_: &Style) -> Option<f32> {
    None
}

fn is_blank(t: &str) -> bool {
    t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}'))
}

/// Converts our computed style into a Taffy style.
fn to_taffy(s: &Style, replaced_ratio: Option<f32>) -> taffy::Style {
    let mut t = taffy::Style::default();
    t.display = taffy::Display::Flex;
    t.box_sizing = if s.border_box { BoxSizing::BorderBox } else { BoxSizing::ContentBox };
    t.position = if s.position == Position::Absolute { taffy::Position::Absolute } else { taffy::Position::Relative };
    if s.position != Position::Static {
        t.inset = Rect { top: lpa(s.inset[0]), right: lpa(s.inset[1]), bottom: lpa(s.inset[2]), left: lpa(s.inset[3]) };
    }
    t.size = Size { width: dim(s.width), height: dim(s.height) };
    t.min_size = Size { width: lpa(s.min_width), height: lpa(s.min_height) };
    t.max_size = Size { width: lpa(s.max_width), height: lpa(s.max_height) };
    t.aspect_ratio = s.aspect_ratio.or(replaced_ratio);
    crate::borders::fix_aspect(s, &mut t); // borders: aspect-ratio with min/max
    t.margin = Rect { top: lpa(s.margin[0]), right: lpa(s.margin[1]), bottom: lpa(s.margin[2]), left: lpa(s.margin[3]) };
    t.padding = Rect { top: lp(s.padding[0]), right: lp(s.padding[1]), bottom: lp(s.padding[2]), left: lp(s.padding[3]) };
    t.border = Rect {
        top: LengthPercentage::length(s.border_width[0]),
        right: LengthPercentage::length(s.border_width[1]),
        bottom: LengthPercentage::length(s.border_width[2]),
        left: LengthPercentage::length(s.border_width[3]),
    };
    t.flex_direction = s.flex_direction.unwrap_or(if s.display == Display::Flex { taffy::FlexDirection::Row } else { taffy::FlexDirection::Column });
    t.flex_wrap = s.flex_wrap;
    if let Some(a) = s.align_items {
        t.align_items = a;
    }
    t.align_self = s.align_self;
    if let Some(a) = s.align_content {
        t.align_content = a;
    }
    if let Some(j) = s.justify_content {
        t.justify_content = j;
    }
    t.gap = Size { width: lp(s.gap.1), height: lp(s.gap.0) };
    crate::grid::to_taffy_hook(s, &mut t); // grid:
    #[cfg(feature = "float")]
    crate::float::to_taffy_hook(s, &mut t); // float:
    t.flex_grow = s.flex_grow;
    t.flex_shrink = s.flex_shrink;
    t.flex_basis = dim(s.flex_basis);
    if s.overflow_hidden {
        t.overflow = Point { x: Overflow::Hidden, y: Overflow::Hidden };
        t.scrollbar_width = 0.0;
    }
    if replaced_ratio.is_some() {
        t.item_is_replaced = true;
    }
    t
}

fn skips(dom: &Dom, styles: &[Option<Rc<Style>>], id: NodeId) -> bool {
    match dom.tag(id) {
        Some(t) => SKIP_TAGS.contains(&t) || styles[id].as_ref().is_none_or(|s| s.display == Display::None),
        None => false,
    }
}

/// The author made this element a flex or grid container: its children are items, whatever their own `display`.
fn holds_items(s: &Style) -> bool {
    #[cfg(feature = "multicol")]
    if s.display == Display::Auto && crate::multicol::is_container(s) {
        return false; // multicol: `gap` is the space between its columns
    }
    matches!(s.display, Display::Flex | Display::Grid) || (s.display == Display::Auto && s.flex_props_set)
}

/// Whether an image has text or an inline element next to it, not counting other images: an icon with its label.
fn beside_text(dom: &Dom, styles: &[Option<Rc<Style>>], id: NodeId) -> bool {
    let Some(p) = dom.nodes[id].parent else { return false };
    let kids = &dom.nodes[p].children;
    let Some(at) = kids.iter().position(|&c| c == id) else { return false };
    let text = |&&c: &&NodeId| match &dom.nodes[c].kind {
        NodeKind::Text(t) if is_blank(t) => None,
        NodeKind::Text(_) => Some(true),
        NodeKind::Element { tag, .. } if skips(dom, styles, c) || matches!(tag.as_str(), "img" | "svg") && styles[c].as_ref().is_some_and(|s| s.display == Display::Auto) => None,
        NodeKind::Element { .. } => match own_level(dom, styles, c) {
            Level::Skip | Level::Abs => None,
            l => Some(l != Level::Block),
        },
        _ => None,
    };
    // (Not too far away: every image in a long row asks.)
    kids[..at].iter().rev().take(50).find_map(|c| text(&c)) == Some(true) || kids[at + 1..].iter().take(50).find_map(|c| text(&c)) == Some(true)
}

/// The default mode's flow level of an element by itself. The author's `display` decides; only without one does the tag:
/// `INLINE_TAGS` are inline, everything else is a block (images too, unless they have text beside them or stand inside an
/// inline element).
fn own_level(dom: &Dom, styles: &[Option<Rc<Style>>], id: NodeId) -> Level {
    let (Some(tag), Some(s)) = (dom.tag(id), styles[id].as_ref()) else { return Level::Skip };
    if skips(dom, styles, id) {
        return Level::Skip;
    }
    if s.position == Position::Absolute {
        return Level::Abs;
    }
    #[cfg(feature = "table")]
    match s.tbl.as_ref().map(|t| t.disp) {
        Some(table::TDisp::InlineTable) => return Level::Atomic,
        Some(_) => return Level::Block,
        None => {}
    }
    // The parent is a flex column as far as this mode is concerned: a box that asks to be placed as a flex item is one.
    let item = s.align_self.is_some() || s.flex_grow > 0.0 || s.margin.contains(&Len::Auto);
    let in_text = || {
        let Some(p) = dom.nodes[id].parent else { return false };
        dom.tag(p) == Some("sumi-bc") || beside_text(dom, styles, id) || (own_level(dom, styles, p) == Level::Inline && !dom.nodes[p].parent.and_then(|g| styles[g].as_ref()).is_some_and(|g| holds_items(g)))
    };
    match s.display {
        _ if s.inline_level && !item => Level::Atomic,
        Display::Auto | Display::Inline if tag == "br" => Level::Br,
        Display::Inline if is_replaced(tag) => Level::Atomic,
        Display::Inline => Level::Inline,
        Display::Auto if INLINE_TAGS.contains(&tag) => Level::Inline,
        Display::Auto if matches!(tag, "img" | "svg") && !item && in_text() => Level::Atomic,
        _ => Level::Block,
    }
}

/// Flow levels of the whole document by the rules of the current mode.
fn flow_levels(dom: &Dom, styles: &[Option<Rc<Style>>]) -> Vec<Level> {
    if standards::on() { levels(dom, |i| standards::own_level(dom, styles, i), standards::is_contents) } else { levels(dom, |i| own_level(dom, styles, i), |_| false) }
}

/// A block inside an inline element cuts that element in two and stands between the halves (CSS 2.2, 9.2.1.1). This is done to
/// the document itself, after the cascade, so that layout only ever sees inline elements with inline content. (An element
/// that is painted as a group cannot be cut, nor one that out-of-flow boxes are placed against. It becomes a block.)
pub fn split_inlines(dom: &mut Dom, styles: &mut Vec<Option<Rc<Style>>>) {
    let mut lv = flow_levels(dom, styles);
    fn inner_first(dom: &Dom, id: NodeId, out: &mut Vec<NodeId>) {
        for &c in &dom.nodes[id].children {
            inner_first(dom, c, out);
        }
        out.push(id);
    }
    let mut order = vec![];
    inner_first(dom, 0, &mut order);
    fn holds_out(dom: &Dom, styles: &[Option<Rc<Style>>], lv: &[Level], id: NodeId) -> bool {
        dom.nodes[id].children.iter().any(|&c| match lv[c] {
            Level::Abs => true,
            Level::Skip => false,
            _ => !styles[c].as_ref().is_some_and(|s| s.is_positioned()) && holds_out(dom, styles, lv, c),
        })
    }
    let own = |dom: &Dom, styles: &[Option<Rc<Style>>], i| if standards::on() { standards::own_level(dom, styles, i) } else { own_level(dom, styles, i) };
    order.retain(|&i| {
        lv[i] == Level::Block
            && own(dom, styles, i) == Level::Inline
            && styles[i].as_ref().is_some_and(|s| s.opacity >= 1.0 && s.fx.is_none() && !(s.is_positioned() && holds_out(dom, styles, &lv, i)))
            && !dom.nodes[i].parent.and_then(|p| styles[p].as_ref()).is_some_and(|p| holds_items(p))
    });
    // Every cut makes a new element. With many nested tags around many blocks the rest stays in one piece, as a block.
    let limit = 4 * dom.nodes.len() + 1000;
    for id in order {
        if dom.nodes.len() > limit {
            break;
        }
        let (Some(up), Some(style)) = (dom.nodes[id].parent, styles[id].clone()) else { continue };
        // runs of inline content (Ok) with the blocks (Err) between them
        let mut parts: Vec<Result<Vec<NodeId>, NodeId>> = vec![Ok(vec![])];
        for k in std::mem::take(&mut dom.nodes[id].children) {
            if lv[k] == Level::Block {
                parts.extend([Err(k), Ok(vec![])]);
            } else if let Some(Ok(run)) = parts.last_mut() {
                run.push(k);
            }
        }
        let n = parts.len();
        let mut out = vec![];
        let mut reuse = Some(id);
        for (i, part) in parts.into_iter().enumerate() {
            let run = match part {
                Err(k) => {
                    dom.nodes[k].parent = Some(up);
                    out.push(k);
                    continue;
                }
                Ok(run) => run,
            };
            // Only the first half has the element's left edge and only the last one its right edge.
            let mut half = (*style).clone();
            for side in [(i > 0).then_some(3), (i + 1 < n).then_some(1)].into_iter().flatten() {
                half.margin[side] = Len::Px(0.0);
                half.padding[side] = Len::Px(0.0);
                half.border_width[side] = 0.0;
            }
            let edge = [1, 3].iter().any(|&k| !matches!(half.margin[k], Len::Px(0.0) | Len::Auto) || half.padding[k] != Len::Px(0.0) || half.border_width[k] > 0.0);
            if !edge && run.iter().all(|&k| matches!(&dom.nodes[k].kind, NodeKind::Text(t) if is_blank(t))) {
                continue;
            }
            let node = reuse.take().unwrap_or_else(|| {
                let kind = dom.nodes[id].kind.clone();
                dom.nodes.push(crate::html::Node { kind, parent: Some(up), children: vec![] });
                styles.push(None);
                lv.push(Level::Inline);
                dom.nodes.len() - 1
            });
            for &k in &run {
                dom.nodes[k].parent = Some(node);
            }
            dom.nodes[node].children = run;
            styles[node] = Some(Rc::new(half));
            lv[node] = Level::Inline;
            out.push(node);
        }
        if let Some(at) = dom.nodes[up].children.iter().position(|&c| c == id) {
            dom.nodes[up].children.splice(at..=at, out);
        }
    }
}

impl LBox {
    /// The width that lines of text in this box have to break at.
    pub(crate) fn line_width(&self) -> f32 {
        if (self.exact_w - self.w).abs() < 1.0 { self.exact_w } else { self.w }
    }
}

/// An inline box that is painted as one group with everything in it: translucent, filtered, masked, blended or at a z-index.
pub(crate) fn grouped(s: &Style) -> bool {
    s.opacity < 1.0 || s.fx.is_some() || s.isolate || s.mix_blend != tiny_skia::BlendMode::SourceOver || (s.z_index.is_some() && s.is_positioned())
}

/// An inline box that needs real geometry. Plain text runs only know colour, font, decoration and a background colour.
fn boxy(s: &Style) -> bool {
    let set = |l: Len| !matches!(l, Len::Auto | Len::Px(0.0));
    let paints = s.background_color.a > 0.0;
    set(s.margin[1])
        || set(s.margin[3])
        || set(s.padding[1])
        || set(s.padding[3])
        || s.border_width.iter().any(|&w| w > 0.0)
        || (paints && (set(s.padding[0]) || set(s.padding[2]) || s.radius.iter().any(|r| set(r.0) || set(r.1))))
        || !s.bg_images.is_empty()
        || !s.box_shadow.is_empty()
        || grouped(s)
        || s.valign != VA::Baseline
        || s.ext.as_ref().is_some_and(|e| e.outline_style != BorderStyle::None)
        || (s.position == Position::Relative && s.inset.iter().any(|&l| set(l)))
}

impl<'a> Builder<'a> {
    fn new(dom: &'a Dom, styles: &'a [Option<Rc<Style>>], eng: &'a mut TextEngine) -> Self {
        Builder {
            dom,
            styles,
            eng,
            tree: TaffyTree::new(),
            boxes: vec![],
            images: HashMap::new(),
            levels: vec![],
            ifc: HashMap::new(),
            detached: HashMap::new(),
            owned: HashSet::new(),
            hoisted: vec![],
            own: vec![],
            view_h: None,
            baselines: styles.iter().flatten().any(|s| [s.align_items, s.align_self].contains(&Some(taffy::AlignItems::BASELINE))),
        }
    }

    /// Boxes made from here until `end_own` go into a Taffy tree of their own.
    fn begin_own(&mut self, in_line: bool) -> (TaffyTree<usize>, usize) {
        self.own.push(in_line);
        (std::mem::replace(&mut self.tree, TaffyTree::new()), self.boxes.len())
    }

    /// Returns that tree and its boxes, without those that belong to a tree nested deeper.
    fn end_own(&mut self, (outer, from): (TaffyTree<usize>, usize)) -> (TaffyTree<usize>, Vec<usize>) {
        self.own.pop();
        let own = std::mem::replace(&mut self.tree, outer);
        let members: Vec<usize> = (from..self.boxes.len()).filter(|i| !self.owned.contains(i)).collect();
        self.owned.extend(members.iter().copied());
        (own, members)
    }

    fn make_box(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str, ratio: Option<f32>) -> usize {
        let idx = self.boxes.len();
        let mut ts = to_taffy(&style, ratio);
        let natural = natural_size(&style);
        if let Some(size) = natural {
            ts.item_is_replaced = true;
            if !children.is_empty() {
                // ::before or ::after: content of its own, which the natural size does not depend on
                ts.size.width = if style.width == Len::Auto { Dimension::length(size) } else { ts.size.width };
                ts.size.height = if style.height == Len::Auto { Dimension::length(size) } else { ts.size.height };
            }
        }
        let node = match &kind {
            BoxKind::Container if !children.is_empty() => {
                let nodes: Vec<TNode> = children.iter().map(|&c| self.boxes[c].node).collect();
                self.tree.new_with_children(ts, &nodes).expect("taffy node")
            }
            BoxKind::Container if natural.is_none() => self.tree.new_leaf(ts).expect("taffy node"),
            _ => self.tree.new_leaf_with_context(ts, idx).expect("taffy node"),
        };
        self.boxes.push(LBox {
            style,
            kind,
            children,
            tag: tag.to_string(),
            node,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            exact_w: 0.0,
            border: [0.0; 4],
            padding: [0.0; 4],
        });
        idx
    }

    /// A part of a line that is already laid out: a box without a node in the layout tree.
    fn piece(&mut self, style: Style, kind: BoxKind, tag: &str) -> usize {
        self.boxes.push(LBox {
            style: Rc::new(style),
            kind,
            children: vec![],
            tag: tag.to_string(),
            node: TNode::new(0),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            exact_w: 0.0,
            border: [0.0; 4],
            padding: [0.0; 4],
        });
        self.boxes.len() - 1
    }

    fn style_of(&self, id: NodeId) -> Option<&Rc<Style>> {
        self.styles[id].as_ref()
    }

    /// Height of an element's content box when its styles make it definite (a length, or percentages of one all the way up).
    fn definite_height(&self, id: NodeId) -> Option<f32> {
        let (Some(tag), Some(s)) = (self.dom.tag(id), self.style_of(id)) else { return self.view_h };
        if tag == "html" && !standards::on() {
            return self.view_h; // transparent in the default mode
        }
        let up = |p: f32| self.definite_height(self.dom.nodes[id].parent?).map(|h| h * p / 100.0);
        let edges: f32 = [s.padding[0], s.padding[2]].iter().map(|l| if let Len::Px(p) = l { *p } else { 0.0 }).sum::<f32>() + s.border_width[0] + s.border_width[2];
        let h = match s.height {
            Len::Px(p) => p,
            Len::Pct(p) => up(p)?,
            Len::Auto => return None,
        };
        Some(if s.border_box { (h - edges).max(0.0) } else { h })
    }

    /// Whether an element's height is settled by the layout around it, so that percentages of it count once that is done: a
    /// stretched flex or grid item, a box held at its top and bottom, a box with an aspect ratio.
    fn settled_height(&self, id: NodeId) -> bool {
        if self.dom.tag(id).is_none_or(|t| t == "html" && !standards::on()) {
            return self.view_h.is_some();
        }
        let (Some(s), Some(up)) = (self.style_of(id), self.dom.nodes[id].parent) else { return false };
        match s.height {
            Len::Px(_) => return true,
            Len::Pct(_) => return self.settled_height(up),
            Len::Auto => {}
        }
        if s.position == Position::Absolute {
            return s.aspect_ratio.is_some() || (s.inset[0] != Len::Auto && s.inset[2] != Len::Auto);
        }
        let Some(p) = self.style_of(up).filter(|p| if standards::on() { matches!(p.display, Display::Flex | Display::Grid) } else { holds_items(p) }) else {
            return s.aspect_ratio.is_some();
        };
        let column = p.display != Display::Grid && p.flex_direction.map_or(p.display == Display::Auto, |d| matches!(d, taffy::FlexDirection::Column | taffy::FlexDirection::ColumnReverse));
        let stretched = s.align_self.or(p.align_items).is_none_or(|a| a == taffy::AlignItems::STRETCH) && !matches!((s.margin[0], s.margin[2]), (Len::Auto, _) | (_, Len::Auto));
        s.aspect_ratio.is_some() || if column { self.settled_height(up) } else { stretched }
    }

    /// Whether plain text runs draw this inline content of `parent` exactly. If not it gets line boxes
    /// (`standards::make_ifc`). So does all text inside a box that stands in a line, so that both follow the same metrics.
    fn plain(&self, parent: &Style, ids: &[NodeId]) -> bool {
        #[cfg(feature = "text-extra")]
        if parent.tx2.as_deref().is_some_and(|t| t.indent != (0.0, 0.0) || t.word_spacing != 0.0 || t.align_last.is_some() || t.tab != 8.0) {
            return false; // text-extra: text-indent, word-spacing, text-align-last and tab-size are line box features
        }
        !self.own.contains(&true) && self.plain_runs(ids, parent.visible)
    }

    fn plain_runs(&self, ids: &[NodeId], visible: bool) -> bool {
        ids.iter().all(|&c| match self.levels[c] {
            // a soft hyphen shows at the end of a line
            Level::Skip => !matches!(&self.dom.nodes[c].kind, NodeKind::Text(t) if t.contains('\u{ad}')),
            Level::Br => true,
            Level::Inline => !self.style_of(c).is_some_and(|s| boxy(s) || s.visible != visible) && self.plain_runs(&self.dom.nodes[c].children, visible),
            Level::Atomic | Level::Abs | Level::Block => false,
        })
    }

    fn skipped(&self, id: NodeId) -> bool {
        skips(self.dom, self.styles, id)
    }

    /// Whether `ids` are nothing but inline content (and at least some of it).
    fn inline_only(&self, ids: &[NodeId]) -> bool {
        let mut any = false;
        for &c in ids {
            match &self.dom.nodes[c].kind {
                NodeKind::Text(t) => any |= !is_blank(t),
                NodeKind::Element { .. } => match self.levels[c] {
                    Level::Skip => {}
                    Level::Inline | Level::Atomic | Level::Br => any = true,
                    Level::Abs | Level::Block => return false,
                },
                _ => {}
            }
        }
        any
    }

    fn build_children(&mut self, parent: &Rc<Style>, ids: &[NodeId], explicit_flex: bool) -> Vec<usize> {
        let mut out: Vec<usize> = vec![];
        let mut pending: Vec<NodeId> = vec![];
        let mut beside: Vec<usize> = vec![]; // out-of-flow boxes met in the middle of inline content: they do not split the line
        for &id in ids {
            match &self.dom.nodes[id].kind {
                NodeKind::Text(t) => {
                    if explicit_flex {
                        if !is_blank(t) {
                            out.extend(self.inline_content(parent, &[id]));
                        }
                    } else {
                        pending.push(id);
                    }
                }
                NodeKind::Element { .. } => match self.levels[id] {
                    Level::Skip => {}
                    Level::Inline | Level::Atomic | Level::Br if !explicit_flex => pending.push(id),
                    Level::Abs if !explicit_flex && !pending.is_empty() => beside.extend(self.build_element(id)),
                    _ => {
                        self.flush_pending(parent, &mut pending, &mut out);
                        out.append(&mut beside);
                        if let Some(b) = self.build_element(id) {
                            out.push(b);
                        }
                    }
                },
                _ => {}
            }
        }
        self.flush_pending(parent, &mut pending, &mut out);
        out.append(&mut beside);
        // `order` (stable)
        out.sort_by_key(|&b| self.boxes[b].style.order);
        out
    }

    fn flush_pending(&mut self, parent: &Rc<Style>, pending: &mut Vec<NodeId>, out: &mut Vec<usize>) {
        if pending.is_empty() {
            return;
        }
        let ids = std::mem::take(pending);
        let significant = ids.iter().any(|&i| match &self.dom.nodes[i].kind {
            NodeKind::Text(t) => !is_blank(t),
            _ => true,
        });
        if significant {
            out.extend(self.inline_content(parent, &ids));
        }
    }

    /// Boxes for a run of inline content: a text box, or line boxes when there is more to draw than text (plus any
    /// out-of-flow boxes found inside it that belong to `parent`).
    fn inline_content(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Vec<usize> {
        if self.plain(parent, ids) {
            return self.anon_text(parent, ids).into_iter().collect();
        }
        let mut out: Vec<usize> = standards::make_ifc(self, parent, ids).into_iter().collect();
        for id in std::mem::take(&mut self.hoisted) {
            out.extend(self.build_element(id));
        }
        out
    }

    fn anon_text(&mut self, parent: &Rc<Style>, ids: &[NodeId]) -> Option<usize> {
        let style = Rc::new(Style::inherit_from(parent));
        let block = self.text_block(&style, ids);
        Some(self.make_box(style, BoxKind::Text(block), vec![], "#text", None))
    }

    fn text_block(&mut self, style: &Rc<Style>, ids: &[NodeId]) -> TextBlock {
        let mut runs = vec![];
        let mut ws = WsState { prev_space: true };
        self.collect_runs(ids, style, 0, &mut ws, &mut runs);
        if style.white_space.collapses_spaces() {
            // Drop trailing collapsible space at the end of the block.
            while let Some(last) = runs.last_mut() {
                if last.text.ends_with(' ') && !last.text.ends_with("\n ") {
                    last.text.pop();
                }
                if last.text.is_empty() {
                    runs.pop();
                } else {
                    break;
                }
            }
        }
        let family = self.eng.resolve_family(&style.font_family);
        let ratio = self.eng.natural_ratio(&family, style.font_weight, style.italic);
        let wrap = if !style.white_space.wraps() {
            WrapMode::None
        } else if style.word_break == WordBreak::BreakAll {
            WrapMode::Glyph
        } else if style.word_break == WordBreak::BreakWord || style.overflow_wrap_break {
            WrapMode::WordOrGlyph
        } else {
            WrapMode::Word
        };
        let mut tb = TextBlock::new(runs, style.text_align, wrap, style.line_clamp, style.text_ellipsis, style.font_size, style.line_height_px(ratio));
        tb.balance = style.tfx.balance; // textfx:
        tb.keep_spaces = !style.white_space.collapses_spaces();
        tb
    }

    fn run_style(&mut self, s: &Style, inline_child: bool) -> RunStyle {
        let family = self.eng.resolve_family(&s.font_family);
        let ratio = self.eng.natural_ratio(&family, s.font_weight, s.italic);
        RunStyle {
            color: s.color,
            size: s.font_size,
            weight: s.font_weight,
            italic: s.italic,
            letter_spacing: s.letter_spacing,
            line_height: s.line_height_px(ratio),
            deco: s.text_deco,
            bg: if inline_child && s.background_color.a > 0.0 { Some(s.background_color) } else { None },
            shadows: s.text_shadow.clone(),
            fx: s.tfx.clone(), // textfx:
            #[cfg(feature = "text-extra")]
            tx2: s.tx2.clone(), // text-extra:
            family,
        }
    }

    fn collect_runs(&mut self, ids: &[NodeId], style: &Rc<Style>, depth: usize, ws: &mut WsState, out: &mut Vec<Run>) {
        for &id in ids {
            match &self.dom.nodes[id].kind {
                NodeKind::Text(t) => {
                    if style.font_size <= 0.0 {
                        continue; // takes no space: the usual way to get rid of the gaps between inline-blocks
                    }
                    let mut s = process_whitespace(t, style.white_space, ws);
                    s = apply_transform(&s, style.text_transform);
                    if !s.is_empty() {
                        let rs = self.run_style(style, depth > 0);
                        out.push(Run { text: s, style: rs });
                    }
                }
                NodeKind::Element { tag, .. } => {
                    if self.skipped(id) {
                        continue;
                    }
                    if tag == "br" {
                        let rs = self.run_style(style, false);
                        out.push(Run { text: "\n".into(), style: rs });
                        ws.prev_space = true;
                        continue;
                    }
                    let Some(cs) = self.style_of(id).cloned() else { continue };
                    let kids = self.dom.nodes[id].children.clone();
                    self.collect_runs(&kids, &cs, depth + 1, ws, out);
                }
                _ => {}
            }
        }
    }

    fn load_image(&mut self, src: &str) -> Option<Rc<Decoded>> {
        if let Some(c) = self.images.get(src) {
            return c.clone();
        }
        let d = img::decode_data_uri(src).map(Rc::new);
        self.images.insert(src.to_string(), d.clone());
        d
    }

    /// svg: box for an svg document; width/height attributes (px or %) act as CSS when CSS leaves them auto.
    fn svg_box(&mut self, style: &Rc<Style>, doc: Rc<crate::svg::SvgDoc>, id: NodeId, tag: &str) -> usize {
        let mut st = (**style).clone();
        let attr_len = |n: &str| {
            self.dom.attr(id, n).and_then(|v| {
                let v = v.trim();
                v.strip_suffix('%').and_then(crate::css::parse_number).map(Len::Pct).or_else(|| crate::css::parse_number(v.trim_end_matches("px")).map(Len::Px))
            })
        };
        if tag == "img" || st.width == Len::Auto {
            if st.width == Len::Auto {
                if let Some(w) = attr_len("width") {
                    st.width = w;
                }
            }
        }
        if st.height == Len::Auto {
            if let Some(h) = attr_len("height") {
                st.height = h;
            }
        }
        let (_, _, r) = doc.intrinsic();
        let ratio = if st.width != Len::Auto && st.height != Len::Auto { None } else { r };
        self.make_box(Rc::new(st), BoxKind::Svg(doc), vec![], tag, ratio)
    }

    fn build_element(&mut self, id: NodeId) -> Option<usize> {
        #[cfg(feature = "table")]
        if let Some(i) = table::build_default(self, id) {
            return Some(i); // table:
        }
        let tag = self.dom.tag(id)?.to_string();
        let style = self.style_of(id)?.clone();
        if tag == "img" {
            if let Some(doc) = self.dom.attr(id, "src").and_then(crate::svg::load_data_uri) {
                return Some(self.svg_box(&style, doc, id, "img")); // svg: <img src="data:image/svg+xml,...">
            }
            let decoded = self.dom.attr(id, "src").and_then(|s| self.load_image(s));
            let mut st = (*style).clone();
            let attr_len = |n: &str| self.dom.attr(id, n).and_then(|v| crate::css::parse_number(v.trim_end_matches("px")).map(Len::Px).or_else(|| v.trim().strip_suffix('%').and_then(crate::css::parse_number).map(Len::Pct)));
            if st.width == Len::Auto {
                if let Some(w) = attr_len("width") {
                    st.width = w;
                }
            }
            if st.height == Len::Auto {
                if let Some(h) = attr_len("height") {
                    st.height = h;
                }
            }
            let ratio = decoded.as_ref().map(|d| d.w as f32 / d.h as f32).or(Some(1.0));
            // The intrinsic ratio counts when one of the dimensions is missing. So is a percentage while its box shrinks to fit.
            let given = |l: Len| l != Len::Auto;
            let limits = [st.min_width, st.max_width, st.min_height, st.max_height].into_iter().any(given);
            let ratio = if given(st.width) && given(st.height) && (limits || !matches!(st.width, Len::Pct(_))) { Some(1.0) } else { ratio };
            return Some(self.make_box(Rc::new(st), BoxKind::Image(decoded), vec![], "img", ratio));
        }
        if tag == "svg" {
            // svg: rendered by crate::svg (box sized from attrs/CSS/viewBox).
            let doc = Rc::new(crate::svg::SvgDoc::from_inline(self.dom, id));
            return Some(self.svg_box(&style, doc, id, "svg"));
        }
        let kids: Vec<NodeId> = self.dom.nodes[id].children.clone();
        let explicit_flex = holds_items(&style);
        #[cfg(feature = "multicol")]
        let columns = crate::multicol::is_container(&style) && !explicit_flex && self.own.is_empty(); // not in lines and table cells
        #[cfg(feature = "multicol")]
        if columns && self.inline_only(&kids) {
            // multicol: a column container holding only inline content flows its text through the columns
            let content = self.inline_content(&style, &kids);
            if !content.is_empty() {
                return Some(self.mc_container(style, content, &tag));
            }
        }
        if !explicit_flex && self.inline_only(&kids) && self.plain(&style, &kids) {
            let block = self.text_block(&style, &kids);
            return Some(self.make_box(style, BoxKind::Text(block), vec![], &tag, None));
        }
        let mut st = style.clone();
        if style.flex_direction.is_none() && style.display == Display::Auto && !style.flex_props_set {
            // UA default for block-level tags: flex column. Handled by `to_taffy` (Display::Auto -> column).
            st = style.clone();
        }
        let children = self.build_children(&style, &kids, explicit_flex);
        #[cfg(feature = "multicol")]
        if columns {
            return Some(self.mc_container(st, children, &tag)); // multicol: wrap the children in column flows
        }
        Some(self.make_box(st, BoxKind::Container, children, &tag, None))
    }

    /// multicol: a column container whose children are wrapped into flow boxes.
    #[cfg(feature = "multicol")]
    fn mc_container(&mut self, style: Rc<Style>, children: Vec<usize>, tag: &str) -> usize {
        let kinds: Vec<_> = children.iter().map(|&c| crate::multicol::kind_of(&self.boxes[c].style)).collect();
        let (kids, _) = crate::multicol::wrap(&style, children, &kinds, &mut |st, k, t| self.make_box(st, BoxKind::Container, k, t, None));
        let idx = self.make_box(style, BoxKind::Container, kids, tag, None);
        crate::multicol::bind(idx);
        idx
    }
}

/// multicol: text/image measuring for the relayout passes.
#[cfg(feature = "multicol")]
pub(crate) fn measure_box_pub(b: &mut LBox, eng: &mut TextEngine, known: Size<Option<f32>>, avail: Size<AvailableSpace>) -> Size<f32> {
    measure_box(b, eng, known, avail)
}

struct WsState {
    prev_space: bool,
}

fn process_whitespace(t: &str, ws: crate::style::WhiteSpace, st: &mut WsState) -> String {
    use crate::style::WhiteSpace::*;
    // Separators that would end a paragraph for the text shaper are spaces to a browser.
    let separates = |c: char| matches!(c, '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let clean;
    let t = if t.contains(separates) {
        clean = t.replace(separates, " ");
        clean.as_str()
    } else {
        t
    };
    match ws {
        Pre | PreWrap => {
            let s = t.replace("\r\n", "\n").replace('\r', "\n");
            if let Some(c) = s.chars().last() {
                st.prev_space = c == ' ' || c == '\n';
            }
            s
        }
        _ => {
            let keep_nl = ws == PreLine;
            let mut out = String::with_capacity(t.len());
            for c in t.chars() {
                if c == '\n' && keep_nl {
                    while out.ends_with(' ') {
                        out.pop();
                    }
                    out.push('\n');
                    st.prev_space = true;
                } else if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                    if !st.prev_space {
                        out.push(' ');
                        st.prev_space = true;
                    }
                } else {
                    out.push(c);
                    st.prev_space = false;
                }
            }
            out
        }
    }
}

fn apply_transform(s: &str, tt: TextTransform) -> String {
    match tt {
        TextTransform::None => s.to_string(),
        TextTransform::Uppercase => s.to_uppercase(),
        TextTransform::Lowercase => s.to_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(s.len());
            let mut start = true;
            for c in s.chars() {
                if start && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                    start = false;
                } else {
                    out.push(c);
                    if c.is_whitespace() {
                        start = true;
                    } else if c.is_alphanumeric() {
                        start = false;
                    }
                }
            }
            out
        }
    }
}

fn measure_box(b: &mut LBox, eng: &mut TextEngine, known: Size<Option<f32>>, avail: Size<AvailableSpace>) -> Size<f32> {
    match &mut b.kind {
        BoxKind::Text(block) => {
            if block.is_empty() {
                return Size { width: known.width.unwrap_or(0.0), height: known.height.unwrap_or(0.0) };
            }
            let nowrap = block.wrap == WrapMode::None;
            let width = match (known.width, avail.width) {
                (Some(w), _) => Some(w),
                (None, AvailableSpace::Definite(w)) => Some(w),
                (None, AvailableSpace::MinContent) => if nowrap { None } else { Some(0.0) },
                (None, AvailableSpace::MaxContent) => None,
            };
            let (w, h) = block.layout(eng, if nowrap && !block.ellipsis { None } else { width });
            Size { width: known.width.unwrap_or_else(|| w.ceil()), height: known.height.unwrap_or(h) }
        }
        BoxKind::Image(d) => {
            let (iw, ih) = d.as_ref().map(|d| (d.w as f32, d.h as f32)).unwrap_or((0.0, 0.0));
            match (known.width, known.height) {
                (Some(w), Some(h)) => Size { width: w, height: h },
                (Some(w), None) => Size { width: w, height: if iw > 0.0 { w * ih / iw } else { 0.0 } },
                (None, Some(h)) => Size { width: if ih > 0.0 { h * iw / ih } else { 0.0 }, height: h },
                (None, None) => Size { width: iw, height: ih },
            }
        }
        BoxKind::Svg(doc) => {
            // svg: intrinsic size from width/height attributes or the viewBox (300x150 fallback like browsers).
            let (iw, ih, ratio) = doc.intrinsic();
            let aw = if let AvailableSpace::Definite(w) = avail.width { Some(w) } else { None };
            match (known.width, known.height) {
                (Some(w), Some(h)) => Size { width: w, height: h },
                (Some(w), None) => Size { width: w, height: ratio.map(|r| w / r).or(ih).unwrap_or(150.0) },
                (None, Some(h)) => Size { width: ratio.map(|r| h * r).or(iw).unwrap_or(300.0), height: h },
                (None, None) => {
                    let w = iw.or(if ratio.is_some() { aw } else { None }).unwrap_or(300.0);
                    Size { width: w, height: ih.or(ratio.map(|r| w / r)).unwrap_or(150.0) }
                }
            }
        }
        BoxKind::Container | BoxKind::Lines(_) => {
            let size = natural_size(&b.style).unwrap_or(0.0);
            Size { width: known.width.unwrap_or(size), height: known.height.unwrap_or(size) }
        }
    }
}

/// First and last baseline of a text box that is `width` wide, from its top edge.
fn text_baselines(b: &mut LBox, eng: &mut TextEngine, width: f32, parent: Option<f32>) -> taffy::Baselines {
    let BoxKind::Text(t) = &mut b.kind else { return taffy::Baselines::NONE };
    if t.is_empty() {
        return taffy::Baselines::NONE;
    }
    let s = &b.style;
    let pad = |k: usize| s.padding[k].resolve(parent.unwrap_or(0.0)).unwrap_or(0.0) + s.border_width[k];
    t.layout(eng, Some((width - pad(1) - pad(3)).max(0.0)));
    let lines = t.lines();
    let at = |l: Option<&crate::text::LineInfo>| l.map(|l| pad(0) + l.baseline);
    taffy::Baselines { first: at(lines.first()), last: at(lines.last()) }
}

/// Builds the box tree for `dom` and runs layout.
pub fn build_and_layout(
    dom: &Dom,
    styles: &[Option<Rc<Style>>],
    root_style: &Style,
    eng: &mut TextEngine,
    opts: &BuildOptions,
) -> LayoutTree {
    #[cfg(feature = "table")]
    table::reset(); // table: per-render table registry
    #[cfg(feature = "multicol")]
    crate::multicol::reset(); // multicol:
    // flow: standards mode builds and lays out the tree itself
    if standards::on() {
        let (boxes, root) = standards::build_and_layout_std(dom, styles, root_style, eng, opts);
        return finish(boxes, root);
    }
    let mut b = Builder::new(dom, styles, eng);
    b.view_h = opts.height;
    b.levels = flow_levels(dom, styles);
    let mut rs = root_style.clone();
    rs.display = Display::Flex;
    rs.flex_direction = Some(taffy::FlexDirection::Column);
    rs.width = Len::Px(opts.width);
    rs.height = opts.height.map(Len::Px).unwrap_or(Len::Auto);
    if let Some(bg) = opts.background {
        rs.background_color = bg;
    }
    rs.flex_shrink = 0.0;
    let root_style = Rc::new(rs);

    // `html` is transparent; `head` and friends are skipped.
    let mut top: Vec<NodeId> = vec![];
    fn flatten(dom: &Dom, ids: &[NodeId], out: &mut Vec<NodeId>) {
        for &i in ids {
            if dom.tag(i) == Some("html") {
                flatten(dom, &dom.nodes[i].children, out);
            } else {
                out.push(i);
            }
        }
    }
    flatten(dom, &dom.nodes[0].children, &mut top);
    let children = b.build_children(&root_style, &top, false);
    let root = b.make_box(root_style, BoxKind::Container, children, "root", None);

    let avail = Size { width: AvailableSpace::Definite(opts.width), height: opts.height.map(AvailableSpace::Definite).unwrap_or(AvailableSpace::MaxContent) };
    let root_node = b.boxes[root].node;
    if !b.ifc.is_empty() {
        // Something needs line boxes: the driver of standards mode lays the tree out (same boxes, same Taffy styles).
        standards::layout_with_lines(&mut b, root, avail);
        return finish(b.boxes, root);
    }
    {
        let Builder { tree, boxes, eng, baselines, .. } = &mut b;
        tree.compute_layout_with_measure(root_node, avail, |inputs, _node, ctx, style| {
            let (parent, leaf) = (inputs.parent_size.width, ctx.copied());
            let mut out = taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, avail| match leaf {
                    #[cfg(feature = "table")]
                    Some(idx) => table::measure_def(boxes, eng, idx, known, avail), // table:
                    #[cfg(not(feature = "table"))]
                    Some(idx) => measure_box(&mut boxes[idx], eng, known, avail),
                    None => Size::ZERO,
                },
            );
            if let (true, Some(idx)) = (*baselines, leaf) {
                out.baselines = text_baselines(&mut boxes[idx], eng, out.size.width, parent);
            }
            out
        })
        .expect("layout");
    }
    for i in 0..b.boxes.len() {
        if b.owned.contains(&i) {
            continue; // laid out by the table that owns its tree
        }
        let l = *b.tree.layout(b.boxes[i].node).expect("layout");
        let bx = &mut b.boxes[i];
        bx.exact_w = b.tree.unrounded_layout(bx.node).size.width;
        bx.x = l.location.x;
        bx.y = l.location.y;
        bx.w = l.size.width;
        bx.h = l.size.height;
        bx.border = [l.border.top, l.border.right, l.border.bottom, l.border.left];
        bx.padding = [l.padding.top, l.padding.right, l.padding.bottom, l.padding.left];
    }
    #[cfg(feature = "table")]
    table::finalize_default(&mut b.boxes, b.eng); // table: final table geometry
    #[cfg(feature = "multicol")]
    {
        // multicol: fix column widths/heights, then slice the flows into columns
        let Builder { tree, boxes, eng, .. } = &mut b;
        let mut host = crate::multicol::def_host::DefHost { boxes, tree, eng, root: root_node, avail };
        crate::multicol::layout_passes(&mut host);
        crate::multicol::slice_all(host.boxes);
    }
    finish(b.boxes, root)
}

/// Last step of both modes: boxes that leave their line for the block around it, then `position:fixed`.
fn finish(mut boxes: Vec<LBox>, root: usize) -> LayoutTree {
    let (w, h) = (boxes[root].w, boxes[root].h);
    let lines = boxes.iter().any(|b| matches!(b.kind, BoxKind::Lines(_)));
    crate::borders::fix_fixed(&mut boxes, root, w, h); // borders: position:fixed
    #[cfg(feature = "css-extra")]
    crate::cssx::fix_fixed_in_transform(&mut boxes, root); // css-extra: transformed containing block
    LayoutTree { boxes, root, width: w, height: h, lines }
}

impl LayoutTree {
    /// Debug view of the computed box tree (absolute coordinates in CSS px).
    pub fn to_json(&self) -> serde_json::Value {
        fn rec(t: &LayoutTree, i: usize, ox: f32, oy: f32) -> serde_json::Value {
            let b = &t.boxes[i];
            let (ax, ay) = (ox + b.x, oy + b.y);
            let mut o = serde_json::json!({
                "tag": b.tag,
                "x": r2(ax), "y": r2(ay), "width": r2(b.w), "height": r2(b.h),
            });
            match &b.kind {
                BoxKind::Text(tb) => {
                    o["text"] = serde_json::Value::String(tb.runs.iter().map(|r| r.text.as_str()).collect::<String>());
                }
                BoxKind::Image(d) => {
                    o["image"] = serde_json::json!(d.as_ref().map(|d| [d.w, d.h]));
                }
                BoxKind::Lines(text) => {
                    o["text"] = serde_json::Value::String(text.to_string());
                }
                BoxKind::Svg(_) => {}
                BoxKind::Container => {
                    // An element with nothing but inline content reports its text either way.
                    if let [only] = b.children[..] {
                        if let BoxKind::Lines(text) = &t.boxes[only].kind {
                            o["text"] = serde_json::Value::String(text.to_string());
                        }
                    }
                }
            }
            if !b.children.is_empty() {
                o["children"] = serde_json::Value::Array(b.children.iter().map(|&c| rec(t, c, ax, ay)).collect());
            }
            o
        }
        fn r2(v: f32) -> f64 {
            ((v as f64) * 100.0).round() / 100.0
        }
        rec(self, self.root, 0.0, 0.0)
    }
}
