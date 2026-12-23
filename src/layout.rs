//! DOM + computed styles -> box tree -> Taffy layout (with a text/image measure callback).

use crate::css::{Len, Rgba};
use crate::html::{Dom, NodeId, NodeKind};
use crate::img::{self, Decoded};
use crate::style::*;
use crate::text::{Run, RunStyle, TextBlock, TextEngine, WrapMode};
use std::collections::HashMap;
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
}

// flow: standards mode (browser block + inline layout) lives in these child modules.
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
    #[cfg(feature = "css-extra")]
    if t.align_self.is_none() && crate::cssx::shrinks(s) {
        t.align_self = Some(taffy::AlignItems::FLEX_START); // css-extra: inline-flex / inline-grid shrink-to-fit
    }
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

impl<'a> Builder<'a> {
    fn make_box(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str, ratio: Option<f32>) -> usize {
        let idx = self.boxes.len();
        let ts = to_taffy(&style, ratio);
        let node = match &kind {
            BoxKind::Container if !children.is_empty() => {
                let nodes: Vec<TNode> = children.iter().map(|&c| self.boxes[c].node).collect();
                self.tree.new_with_children(ts, &nodes).expect("taffy node")
            }
            BoxKind::Container => self.tree.new_leaf(ts).expect("taffy node"),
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
            border: [0.0; 4],
            padding: [0.0; 4],
        });
        idx
    }

    fn style_of(&self, id: NodeId) -> Option<&Rc<Style>> {
        self.styles[id].as_ref()
    }

    fn is_inline_level(&self, id: NodeId) -> bool {
        let Some(tag) = self.dom.tag(id) else { return false };
        let Some(s) = self.style_of(id) else { return false };
        (tag == "br" || INLINE_TAGS.contains(&tag)) && matches!(s.display, Display::Auto | Display::Inline) && s.position != Position::Absolute
    }

    fn skipped(&self, id: NodeId) -> bool {
        match self.dom.tag(id) {
            Some(t) => SKIP_TAGS.contains(&t) || self.style_of(id).is_none_or(|s| s.display == Display::None),
            None => false,
        }
    }

    /// Whether the subtree below `ids` has anything that produces boxes/text.
    fn has_content(&self, ids: &[NodeId]) -> bool {
        ids.iter().any(|&c| match &self.dom.nodes[c].kind {
            NodeKind::Text(t) => !is_blank(t),
            NodeKind::Element { .. } => !self.skipped(c),
            _ => false,
        })
    }

    fn inline_only(&self, ids: &[NodeId]) -> bool {
        let mut any = false;
        for &c in ids {
            match &self.dom.nodes[c].kind {
                NodeKind::Text(t) => any |= !is_blank(t),
                NodeKind::Element { .. } => {
                    if self.skipped(c) {
                        continue;
                    }
                    if !self.is_inline_level(c) {
                        return false;
                    }
                    // An inline element that itself holds block content makes the parent a flex container.
                    let kids = &self.dom.nodes[c].children;
                    if self.dom.tag(c) != Some("br") && !self.inline_only_or_empty(kids) {
                        return false;
                    }
                    any = true;
                }
                _ => {}
            }
        }
        any
    }

    fn inline_only_or_empty(&self, ids: &[NodeId]) -> bool {
        !self.has_content(ids) || self.inline_only(ids)
    }

    fn build_children(&mut self, parent: &Rc<Style>, ids: &[NodeId], explicit_flex: bool) -> Vec<usize> {
        let mut out: Vec<usize> = vec![];
        let mut pending: Vec<NodeId> = vec![];
        for &id in ids {
            match &self.dom.nodes[id].kind {
                NodeKind::Text(t) => {
                    if explicit_flex {
                        if !is_blank(t) {
                            if let Some(b) = self.anon_text(parent, &[id]) {
                                out.push(b);
                            }
                        }
                    } else {
                        pending.push(id);
                    }
                }
                NodeKind::Element { .. } => {
                    if self.skipped(id) {
                        continue;
                    }
                    if !explicit_flex && self.is_inline_level(id) {
                        pending.push(id);
                    } else {
                        self.flush_pending(parent, &mut pending, &mut out);
                        if let Some(b) = self.build_element(id) {
                            out.push(b);
                        }
                    }
                }
                _ => {}
            }
        }
        self.flush_pending(parent, &mut pending, &mut out);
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
            if let Some(b) = self.anon_text(parent, &ids) {
                out.push(b);
            }
        }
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
            // Only use the intrinsic ratio when one of the dimensions is missing.
            let ratio = if st.width != Len::Auto && st.height != Len::Auto { None } else { ratio };
            return Some(self.make_box(Rc::new(st), BoxKind::Image(decoded), vec![], "img", ratio.or(Some(1.0)).filter(|_| true)));
        }
        if tag == "svg" {
            // svg: rendered by crate::svg (box sized from attrs/CSS/viewBox).
            let doc = Rc::new(crate::svg::SvgDoc::from_inline(self.dom, id));
            return Some(self.svg_box(&style, doc, id, "svg"));
        }
        let kids: Vec<NodeId> = self.dom.nodes[id].children.clone();
        let explicit_flex = style.display == Display::Flex || (style.display == Display::Auto && style.flex_props_set) || style.display == Display::Grid;
        #[cfg(feature = "multicol")]
        if crate::multicol::is_container(&style) && !explicit_flex && self.inline_only(&kids) {
            // multicol: a column container holding only inline content flows its text through the columns
            if let Some(t) = self.anon_text(&style, &kids) {
                return Some(self.mc_container(style, vec![t], &tag));
            }
        }
        if self.inline_only(&kids) && !explicit_flex {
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
        if crate::multicol::is_container(&style) && !explicit_flex {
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
    match ws {
        Pre | PreWrap => {
            let s = t.replace("\r\n", "\n");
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
        BoxKind::Container => Size::ZERO,
    }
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
        let (w, h) = (boxes[root].w, boxes[root].h);
        return LayoutTree { boxes, root, width: w, height: h };
    }
    let mut b = Builder { dom, styles, eng, tree: TaffyTree::new(), boxes: vec![], images: HashMap::new() };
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
    {
        let Builder { tree, boxes, eng, .. } = &mut b;
        tree.compute_layout_with_measure(root_node, avail, |inputs, _node, ctx, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, avail| match ctx {
                    #[cfg(feature = "table")]
                    Some(idx) => table::measure_def(boxes, eng, *idx, known, avail), // table:
                    #[cfg(not(feature = "table"))]
                    Some(idx) => measure_box(&mut boxes[*idx], eng, known, avail),
                    None => Size::ZERO,
                },
            )
        })
        .expect("layout");
    }
    for i in 0..b.boxes.len() {
        #[cfg(feature = "table")]
        if table::owned(i) {
            continue; // table: boxes of a table's private tree are laid out by the table
        }
        let l = *b.tree.layout(b.boxes[i].node).expect("layout");
        let bx = &mut b.boxes[i];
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
    let (w, h) = (b.boxes[root].w, b.boxes[root].h);
    crate::borders::fix_fixed(&mut b.boxes, root, w, h); // borders: position:fixed
    #[cfg(feature = "css-extra")]
    crate::cssx::fix_fixed_in_transform(&mut b.boxes, root); // css-extra: transformed containing block
    LayoutTree { boxes: b.boxes, root, width: w, height: h }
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
                BoxKind::Svg(_) => {}
                BoxKind::Container => {}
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
