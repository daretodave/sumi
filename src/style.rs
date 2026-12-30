//! Computed style: UA defaults + stylesheet cascade + inline styles, with inheritance.

use crate::css::*;
use crate::values;
use crate::gradient::{self, Gradient};
use crate::html::{Dom, NodeId, NodeKind};
use crate::shadow::{Shadow, parse_shadows};
use std::collections::HashMap;
use std::rc::Rc;
use taffy::{AlignContent, AlignItems, AlignSelf, FlexDirection, FlexWrap, JustifyContent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// Not specified by the author: block-level tags become flex columns (or text containers).
    Auto,
    Flex,
    None,
    Block,
    Inline,
    Grid,
}

/// `vertical-align` of an inline-level box.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Right,
    Center,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhiteSpace {
    Normal,
    Nowrap,
    Pre,
    PreWrap,
    PreLine,
}

impl WhiteSpace {
    pub fn collapses_spaces(self) -> bool {
        matches!(self, WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine)
    }
    pub fn wraps(self) -> bool {
        matches!(self, WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine)
    }
    pub fn keeps_newlines(self) -> bool {
        matches!(self, WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::PreLine)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordBreak {
    Normal,
    BreakAll,
    BreakWord,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Num(f32),
    Px(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TextDeco {
    pub underline: bool,
    pub line_through: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Solid,
    Dashed,
    Dotted,
    // borders: extra styles
    Double,
    Groove,
    Ridge,
    Inset,
    Outset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectFit {
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BgImage {
    Gradient(Gradient),
    Url(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BgSize {
    Auto,
    Cover,
    Contain,
    Explicit(Len, Len),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tf {
    Translate(Len, Len),
    Scale(f32, f32),
    Rotate(f32),
    Skew(f32, f32),
    Matrix([f32; 6]),
}

#[derive(Clone, Debug)]
pub struct Style {
    // ---- inherited
    pub color: Rgba,
    pub font_family: Rc<Vec<String>>,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub text_align: TextAlign,
    pub text_transform: TextTransform,
    pub text_deco: TextDeco,
    pub white_space: WhiteSpace,
    pub word_break: WordBreak,
    pub overflow_wrap_break: bool,
    pub text_shadow: Rc<Vec<Shadow>>,
    pub visible: bool,
    pub custom: Rc<HashMap<String, String>>,
    // ---- non-inherited
    pub display: Display,
    /// The box is inline-level on the outside (`inline-block`, `inline-flex`, `inline-grid`): it sits in a line of text.
    pub inline_level: bool,
    pub valign: VA,
    pub position: Position,
    pub inset: [Len; 4], // top right bottom left
    pub width: Len,
    pub height: Len,
    pub min_width: Len,
    pub min_height: Len,
    pub max_width: Len,
    pub max_height: Len,
    pub aspect_ratio: Option<f32>,
    pub margin: [Len; 4],
    pub padding: [Len; 4],
    pub border_width: [f32; 4],
    pub border_color: [Rgba; 4],
    pub border_style: [BorderStyle; 4],
    pub radius: [(Len, Len); 4], // TL TR BR BL
    pub border_box: bool,
    pub overflow_hidden: bool,
    pub flex_direction: Option<FlexDirection>,
    pub flex_wrap: FlexWrap,
    pub justify_content: Option<JustifyContent>,
    pub align_items: Option<AlignItems>,
    pub align_self: Option<AlignSelf>,
    pub align_content: Option<AlignContent>,
    pub gap: (Len, Len), // row, column
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Len,
    pub order: i32,
    pub z_index: Option<i32>,
    pub opacity: f32,
    pub background_color: Rgba,
    pub bg_images: Vec<BgImage>,
    pub bg_sizes: Vec<BgSize>,
    pub bg_positions: Vec<(Len, Len)>,
    pub bg_repeats: Vec<(bool, bool)>,
    // bgclip: per-layer clip/origin/blend/space-round extras, mix-blend-mode, isolation.
    pub bg_ext: Vec<crate::bgclip::BgExt>,
    pub mix_blend: tiny_skia::BlendMode,
    pub isolate: bool,
    pub box_shadow: Vec<Shadow>,
    pub transform: Vec<Tf>,
    pub transform_origin: (Len, Len),
    pub object_fit: ObjectFit,
    pub object_position: (Len, Len),
    pub line_clamp: Option<usize>,
    pub text_ellipsis: bool,
    /// Set when the author specified any flex-container property (used to decide if an inline-only box is a flex container).
    pub flex_props_set: bool,
    pub font_size_explicit: bool,
    pub grid: Option<Rc<crate::grid::GridStyle>>, // grid:
    #[cfg(feature = "float")]
    pub flt: Option<Rc<crate::float::FloatStyle>>, // float: float / clear / shape-outside
    /// filter / clip-path / mask bundle (None unless the author set one).
    pub fx: Option<Rc<crate::filter::Fx>>, // fx:
    /// textfx: stroke, decoration extras, font features, text-wrap.
    pub tfx: crate::textfx::TextFx,
    /// borders / transform3d / stacking extension data (allocated on first use)
    pub ext: Option<Rc<crate::borders::Ext>>,
    /// table: display type and table properties (None for non-table boxes).
    #[cfg(feature = "table")]
    pub tbl: Option<Rc<crate::layout::table::TblStyle>>,
    /// multicol: column-*, break-*, orphans/widows (None unless the author set one).
    #[cfg(feature = "multicol")]
    pub mcol: Option<Rc<crate::multicol::McolStyle>>,
    #[cfg(feature = "text-extra")]
    pub tx2: Option<Rc<crate::textx::Tx2>>, // text-extra: inherited
    /// css-extra: overflow-clip-margin.
    #[cfg(feature = "css-extra")]
    pub cssx: Option<Rc<crate::cssx::CssxStyle>>,
    /// forms: the box is a check box or radio button in its native look.
    #[cfg(feature = "forms")]
    pub native: Option<crate::forms::Native>,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            color: Rgba::BLACK,
            font_family: Rc::new(vec!["Inter".to_string()]),
            font_size: 16.0,
            font_weight: 400,
            italic: false,
            line_height: LineHeight::Normal,
            letter_spacing: 0.0,
            text_align: TextAlign::Left,
            text_transform: TextTransform::None,
            text_deco: TextDeco::default(),
            white_space: WhiteSpace::Normal,
            word_break: WordBreak::Normal,
            overflow_wrap_break: false,
            text_shadow: Rc::new(vec![]),
            visible: true,
            custom: Rc::new(HashMap::new()),
            display: Display::Auto,
            inline_level: false,
            valign: VA::Baseline,
            position: Position::Static,
            inset: [Len::Auto; 4],
            width: Len::Auto,
            height: Len::Auto,
            min_width: Len::Auto,
            min_height: Len::Auto,
            max_width: Len::Auto,
            max_height: Len::Auto,
            aspect_ratio: None,
            margin: [Len::Px(0.0); 4],
            padding: [Len::Px(0.0); 4],
            border_width: [0.0; 4],
            border_color: [Rgba::BLACK; 4],
            border_style: [BorderStyle::None; 4],
            radius: [(Len::Px(0.0), Len::Px(0.0)); 4],
            border_box: false,
            overflow_hidden: false,
            flex_direction: None,
            flex_wrap: FlexWrap::NoWrap,
            justify_content: None,
            align_items: None,
            align_self: None,
            align_content: None,
            gap: (Len::Px(0.0), Len::Px(0.0)),
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Len::Auto,
            order: 0,
            z_index: None,
            opacity: 1.0,
            background_color: Rgba::TRANSPARENT,
            bg_images: vec![],
            bg_sizes: vec![],
            bg_positions: vec![],
            bg_repeats: vec![],
            bg_ext: vec![],
            mix_blend: tiny_skia::BlendMode::SourceOver,
            isolate: false,
            box_shadow: vec![],
            transform: vec![],
            transform_origin: (Len::Pct(50.0), Len::Pct(50.0)),
            object_fit: ObjectFit::Fill,
            object_position: (Len::Pct(50.0), Len::Pct(50.0)),
            line_clamp: None,
            text_ellipsis: false,
            flex_props_set: false,
            font_size_explicit: false,
            grid: None, // grid:
            #[cfg(feature = "float")]
            flt: None, // float:
            fx: None, // fx:
            tfx: Default::default(),
            ext: None,
            #[cfg(feature = "table")]
            tbl: None, // table:
            #[cfg(feature = "multicol")]
            mcol: None, // multicol:
            #[cfg(feature = "text-extra")]
            tx2: None,
            #[cfg(feature = "css-extra")]
            cssx: None,
            #[cfg(feature = "forms")]
            native: None,
        }
    }
}

impl Style {
    /// A fresh style that inherits the inheritable properties from `parent`.
    pub fn inherit_from(parent: &Style) -> Style {
        Style {
            color: parent.color,
            font_family: parent.font_family.clone(),
            font_size: parent.font_size,
            font_weight: parent.font_weight,
            italic: parent.italic,
            line_height: parent.line_height,
            letter_spacing: parent.letter_spacing,
            text_align: parent.text_align,
            text_transform: parent.text_transform,
            text_deco: parent.text_deco,
            white_space: parent.white_space,
            word_break: parent.word_break,
            overflow_wrap_break: parent.overflow_wrap_break,
            text_shadow: parent.text_shadow.clone(),
            tfx: parent.tfx.clone(), // textfx:
            #[cfg(feature = "text-extra")]
            tx2: crate::textx::inherit(&parent.tx2), // text-extra:
            visible: parent.visible,
            custom: parent.custom.clone(),
            ..Style::default()
        }
    }

    pub fn is_positioned(&self) -> bool {
        self.position != Position::Static
    }

    /// Line height in px for this style's own font size, given the font's natural ratio.
    pub fn line_height_px(&self, natural_ratio: f32) -> f32 {
        match self.line_height {
            LineHeight::Normal => self.font_size * natural_ratio,
            LineHeight::Num(n) => self.font_size * n,
            LineHeight::Px(p) => p,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// UA stylesheet
// ---------------------------------------------------------------------------------------------

fn ua_css(tag: &str) -> &'static str {
    match tag {
        "h1" => "font-size:32px;font-weight:700;margin:21px 0",
        "h2" => "font-size:24px;font-weight:700;margin:19px 0",
        "h3" => "font-size:19px;font-weight:700;margin:18px 0",
        "h4" => "font-size:16px;font-weight:700;margin:21px 0",
        "h5" => "font-size:13px;font-weight:700;margin:22px 0",
        "h6" => "font-size:11px;font-weight:700;margin:24px 0",
        "p" => "margin:16px 0",
        "sup" => "font-size:83.33%;vertical-align:super",
        "sub" => "font-size:83.33%;vertical-align:sub",
        "b" | "strong" => "font-weight:700",
        "i" | "em" | "cite" | "dfn" => "font-style:italic",
        "u" | "a" | "ins" => "text-decoration:underline",
        "s" | "del" | "strike" => "text-decoration:line-through",
        "ul" | "ol" => "margin:16px 0;padding-left:24px",
        "small" => "font-size:83.33%",
        "big" => "font-size:1.2em", // textfx: relative
        "mark" => "background-color:#ff0;color:#000",
        "code" | "kbd" | "samp" | "tt" => "font-family:monospace",
        "pre" => "font-family:monospace;white-space:pre;margin:16px 0",
        "body" => "flex-grow:1",
        _ => "",
    }
}

pub const BLOCKY: &[&str] = &[
    "div", "section", "article", "header", "footer", "main", "nav", "aside", "ul", "ol", "li", "p", "h1", "h2", "h3",
    "h4", "h5", "h6", "blockquote", "figure", "figcaption", "body", "html", "pre", "form", "fieldset", "address",
    "details", "summary", "dl", "dt", "dd", "hgroup", "center", "label", "button", "table", "tbody", "tr", "td", "th",
];
pub const INLINE_TAGS: &[&str] = &[
    "span", "b", "strong", "i", "em", "u", "a", "code", "small", "mark", "s", "del", "ins", "sub", "sup", "kbd",
    "samp", "tt", "cite", "dfn", "abbr", "q", "var", "time", "font", "strike", "big", "bdi", "bdo", "data", "acronym", "label", "output",
    "::before", "::after", "::first-letter",
];

// ---------------------------------------------------------------------------------------------
// Cascade
// ---------------------------------------------------------------------------------------------

pub struct StyleCtx<'a> {
    pub dom: &'a Dom,
    pub sheet: &'a Stylesheet,
    pub vw: f32,
    pub vh: f32,
    pub root_style: Style,
}

/// Computes the style for every element node (indexed by node id). Text nodes get `None`.
pub fn compute_all(cx: &StyleCtx) -> Vec<Option<Rc<Style>>> {
    let mut out: Vec<Option<Rc<Style>>> = vec![None; cx.dom.nodes.len()];
    values::reset(cx.dom.nodes.len(), cx.vw, cx.vh); // values: box estimates
    let root = Rc::new(cx.root_style.clone());
    fn walk(cx: &StyleCtx, id: NodeId, parent: &Rc<Style>, out: &mut Vec<Option<Rc<Style>>>) {
        let mut parent_for_children = parent.clone();
        if matches!(cx.dom.nodes[id].kind, NodeKind::Element { .. }) {
            let s = Rc::new(compute_element(cx, id, parent));
            out[id] = Some(s.clone());
            parent_for_children = s;
        }
        for &c in &cx.dom.nodes[id].children {
            walk(cx, c, &parent_for_children, out);
        }
    }
    walk(cx, 0, &root, &mut out);
    out
}

fn compute_element(cx: &StyleCtx, id: NodeId, parent: &Style) -> Style {
    let dom = cx.dom;
    let tag = dom.tag(id).unwrap_or("");
    // (important, specificity, order, decl)
    let mut decls: Vec<(bool, u32, usize, &Declaration)> = Vec::new();
    // flow: standards mode uses the full browser UA sheet (src/ua.css)
    let ua = if crate::layout::standards::on() { crate::layout::standards::ua_decls(dom, id) } else { parse_declarations(ua_css(tag)) };
    #[cfg(feature = "table")]
    let ua = crate::layout::table::with_ua(ua, dom, id, tag); // table: UA defaults + legacy attributes
    #[cfg(feature = "forms")]
    let ua = {
        // forms: native look of form controls (UA level, below every author rule)
        let mut u = ua;
        u.extend(crate::forms::ua_decls(dom, id));
        u
    };
    for (i, d) in ua.iter().enumerate() {
        decls.push((d.important, 0, i, d));
    }
    for r in &cx.sheet.rules {
        if selector_matches(&r.selector, dom, id) && crate::atrules::container_ok(r.order, dom, id) {
            for d in r.decls.iter() {
                let boost = crate::atrules::rule_boost(r.order);
                #[cfg(feature = "css-extra")]
                let boost = crate::cssx::important_boost(boost, d.important); // css-extra: layered !important reversal
                decls.push((d.important, r.selector.specificity + 1 + boost, 1000 + r.order, d));
            }
        }
    }
    let inline = dom.attr(id, "style").map(parse_declarations).unwrap_or_default();
    for (i, d) in inline.iter().enumerate() {
        decls.push((d.important, 100_000 + crate::atrules::inline_boost(), i, d));
    }
    decls.sort_by_key(|&(imp, spec, ord, _)| (imp, spec, ord));
    #[cfg(feature = "css-extra")]
    crate::cssx::resolve_reverts(&mut decls); // css-extra: revert / revert-layer

    let mut style = Style::inherit_from(parent);
    #[cfg(feature = "css-extra")]
    if crate::cssx::has_registered() {
        crate::cssx::reset_noninherited(Rc::make_mut(&mut style.custom)); // css-extra: @property inherits:false
    }
    // Custom properties first (they may be used by var() in any declaration).
    let mut custom: Option<HashMap<String, String>> = None;
    for &(_, _, _, d) in &decls {
        if d.name.starts_with("--") {
            custom.get_or_insert_with(|| (*style.custom).clone()).insert(d.name.clone(), d.value.clone());
        }
    }
    #[cfg(feature = "forms")]
    for &(_, _, _, d) in &decls {
        // forms: accent-color travels as a custom property so the control parts can read it with var()
        if d.name == "accent-color" {
            let v = d.value.trim();
            let v = if v.eq_ignore_ascii_case("auto") { "#0075ff" } else { v };
            custom.get_or_insert_with(|| (*style.custom).clone()).insert("--sumi-accent".to_string(), v.to_string());
        }
    }
    if let Some(c) = custom {
        style.custom = Rc::new(c);
    }
    // css-animation: animated custom properties (discrete)
    #[cfg(feature = "css-animation")]
    if crate::cssanim::active() {
        let pairs: Vec<(&str, &str)> = decls.iter().map(|(_, _, _, d)| (d.name.as_str(), d.value.as_str())).collect();
        if let Some(c) = crate::cssanim::custom(&pairs, &style.custom) {
            style.custom = Rc::new(c);
        }
    }
    #[cfg(feature = "css-extra")]
    if crate::cssx::has_registered() {
        crate::cssx::finalize_registered(Rc::make_mut(&mut style.custom)); // css-extra: @property syntax / initial-value
    }
    #[cfg(feature = "css-extra")]
    crate::cssx::record_custom(id, &style.custom);
    let resolved: Vec<(String, String)> = decls
        .iter()
        .filter(|(_, _, _, d)| !d.name.starts_with("--"))
        .filter_map(|(_, _, _, d)| {
            let v = if d.value.contains("var(") { substitute_vars(&d.value, &style.custom, 0)? } else { d.value.clone() };
            Some((d.name.clone(), v))
        })
        .collect();

    #[cfg(feature = "css-extra")]
    let resolved = {
        let mut r = resolved;
        crate::cssx::subst_values(&mut r, dom, id, cx.vw, cx.vh); // css-extra: cq units, typed attr()
        crate::cssx::apply_zoom(&mut r, dom, id); // css-extra: zoom
        r
    };
    #[cfg(feature = "forms")]
    let resolved = crate::forms::outer_display(resolved, dom, id); // forms: controls lay out their own parts
    values::note_container(id, &resolved); // values: @container
    let resolved = values::normalize(resolved, parent); // values: shorthand expansion
    let bx = values::containing_box(dom, id);
    let mut lctx = LenCtx { font_size: parent.font_size, root_font_size: cx.root_style.font_size, vw: cx.vw, vh: cx.vh };
    // css-animation: sampled keyframe values override the cascaded declarations
    #[cfg(feature = "css-animation")]
    let resolved = crate::cssanim::apply(resolved, parent, &lctx, bx, &style.custom);
    // font-size first, so that em units elsewhere resolve against the element's own size.
    for (_, v) in resolved.iter().filter(|(n, _)| n == "font-size") {
        let v = values::math("font-size", v, &lctx, bx); // values: calc()/units
        apply_font_size(&mut style, &v, parent.font_size, &lctx);
    }
    lctx.font_size = style.font_size;
    // values: `color` first so currentColor in earlier-declared properties sees the final color
    for (n, v) in resolved.iter().filter(|(n, _)| n == "color") {
        if !values::keyword(&mut style, parent, n, v) {
            apply(&mut style, n, v, &lctx);
        }
    }
    for (n, v) in &resolved {
        if n != "font-size" && n != "color" {
            let v = values::math(n, v, &lctx, bx); // values: calc()/units
            if values::keyword(&mut style, parent, n, &v) {
                continue;
            }
            apply(&mut style, n, &v, &lctx);
        }
    }
    values::record(dom, id, &style);
    // flow: record display / list-style for standards mode
    if crate::layout::standards::on() {
        crate::layout::standards::record(id, dom.nodes[id].parent, &resolved);
        #[cfg(feature = "text-extra")]
        crate::textx::list_marker(dom, id, &mut style, crate::layout::standards::is_list_item(id)); // text-extra: list markers
    }
    // A decoration is drawn by the element that declares it and does not reach into atomic inlines (an inline-block in a link).
    if style.inline_level && !resolved.iter().any(|(n, _)| n.starts_with("text-decoration")) {
        style.text_deco = TextDeco::default();
        style.tfx.overline = false;
    }
    crate::borders::finish(&mut style); // borders: late-bound currentcolor
    #[cfg(feature = "table")]
    crate::layout::table::finish(&mut style, &resolved, &lctx); // table: display type + table properties
    #[cfg(feature = "forms")]
    crate::forms::finish(&mut style, dom, id); // forms: native check boxes and radio buttons
    style
}

pub(crate) fn substitute_vars(v: &str, vars: &HashMap<String, String>, depth: u32) -> Option<String> {
    if depth > 8 {
        return None;
    }
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find("var(") {
        out.push_str(&rest[..p]);
        let inner_start = p + 4;
        let mut depth_p = 1;
        let mut end = None;
        for (i, ch) in rest[inner_start..].char_indices() {
            match ch {
                '(' => depth_p += 1,
                ')' => {
                    depth_p -= 1;
                    if depth_p == 0 {
                        end = Some(inner_start + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        let inner = &rest[inner_start..end];
        let (name, fallback) = match inner.split_once(',') {
            Some((n, f)) => (n.trim(), Some(f.trim())),
            None => (inner.trim(), None),
        };
        let val = match vars.get(name) {
            Some(v) => v.clone(),
            None => fallback?.to_string(),
        };
        out.push_str(&substitute_vars(&val, vars, depth + 1)?);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn apply_font_size(s: &mut Style, v: &str, parent_fs: f32, lctx: &LenCtx) {
    let v = v.trim().to_ascii_lowercase();
    let size = match v.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "larger" => Some(parent_fs * 1.2),
        "smaller" => Some(parent_fs / 1.2),
        _ => match parse_len(&v, lctx) {
            Some(Len::Px(p)) => Some(p),
            Some(Len::Pct(p)) => Some(parent_fs * p / 100.0),
            _ => None,
        },
    };
    if let Some(sz) = size.filter(|s| *s >= 0.0) {
        s.font_size = sz;
        s.font_size_explicit = true;
    }
}

// ---------------------------------------------------------------------------------------------
// Property application
// ---------------------------------------------------------------------------------------------

fn parse_box4<T: Copy>(value: &str, mut f: impl FnMut(&str) -> Option<T>) -> Option<[T; 4]> {
    let toks = split_top(value, ' ');
    let vals: Option<Vec<T>> = toks.iter().map(|t| f(t)).collect();
    let v = vals?;
    match v.len() {
        1 => Some([v[0]; 4]),
        2 => Some([v[0], v[1], v[0], v[1]]),
        3 => Some([v[0], v[1], v[2], v[1]]),
        4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

fn parse_border_width(t: &str, lctx: &LenCtx) -> Option<f32> {
    match t.to_ascii_lowercase().as_str() {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        other => parse_px(other, lctx).filter(|v| *v >= 0.0),
    }
}

fn parse_border_style(t: &str) -> Option<BorderStyle> {
    Some(match t.to_ascii_lowercase().as_str() {
        "none" | "hidden" => BorderStyle::None,
        "solid" => BorderStyle::Solid,
        "double" => BorderStyle::Double,
        "groove" => BorderStyle::Groove,
        "ridge" => BorderStyle::Ridge,
        "inset" => BorderStyle::Inset,
        "outset" => BorderStyle::Outset,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        _ => return None,
    })
}

/// side index: 0 top, 1 right, 2 bottom, 3 left
fn apply_border_shorthand(s: &mut Style, sides: &[usize], value: &str, lctx: &LenCtx) {
    let mut w = None;
    let mut st = None;
    let mut col = None;
    for t in split_top(value, ' ') {
        if let Some(x) = parse_border_style(t) {
            st = Some(x);
        } else if let Some(x) = parse_border_width(t, lctx) {
            w = Some(x);
        } else if let Some(c) = parse_color(t, s.color) {
            col = Some(c);
        } else {
            return;
        }
    }
    for &i in sides {
        s.border_style[i] = st.unwrap_or(BorderStyle::Solid);
        s.border_width[i] = w.unwrap_or(3.0);
        s.border_color[i] = col.unwrap_or(s.color);
    }
    if st == Some(BorderStyle::None) {
        for &i in sides {
            s.border_width[i] = 0.0;
        }
    }
}

fn parse_radius_value(t: &str, lctx: &LenCtx) -> Option<Len> {
    match parse_len(t, lctx)? {
        Len::Auto => None,
        l => Some(l),
    }
}

fn parse_flex_direction(v: &str) -> Option<FlexDirection> {
    Some(match v {
        "row" => FlexDirection::Row,
        "row-reverse" => FlexDirection::RowReverse,
        "column" => FlexDirection::Column,
        "column-reverse" => FlexDirection::ColumnReverse,
        _ => return None,
    })
}

fn parse_flex_wrap(v: &str) -> Option<FlexWrap> {
    Some(match v {
        "nowrap" => FlexWrap::NoWrap,
        "wrap" => FlexWrap::Wrap,
        "wrap-reverse" => FlexWrap::WrapReverse,
        _ => return None,
    })
}

fn parse_justify(v: &str) -> Option<JustifyContent> {
    Some(match v {
        "flex-start" | "start" | "left" | "normal" => JustifyContent::FLEX_START,
        "flex-end" | "end" | "right" => JustifyContent::FLEX_END,
        "center" => JustifyContent::CENTER,
        "space-between" => JustifyContent::SPACE_BETWEEN,
        "space-around" => JustifyContent::SPACE_AROUND,
        "space-evenly" => JustifyContent::SPACE_EVENLY,
        "stretch" => JustifyContent::STRETCH,
        _ => return None,
    })
}

fn parse_align_items(v: &str) -> Option<AlignItems> {
    Some(match v {
        "flex-start" | "start" | "self-start" => AlignItems::FLEX_START,
        "flex-end" | "end" | "self-end" => AlignItems::FLEX_END,
        "center" => AlignItems::CENTER,
        "baseline" => AlignItems::BASELINE,
        "stretch" | "normal" => AlignItems::STRETCH,
        _ => return None,
    })
}

fn parse_align_self(v: &str) -> Option<Option<AlignSelf>> {
    if v == "auto" {
        return Some(None);
    }
    parse_align_items(v).map(Some)
}

pub fn parse_transform(value: &str, lctx: &LenCtx) -> Option<Vec<Tf>> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(vec![]);
    }
    let mut out = vec![];
    for f in split_top(value, ' ') {
        let (name, args) = split_function(f)?;
        let a: Vec<&str> = split_top(args, ',');
        let num = |i: usize| a.get(i).and_then(|s| parse_number(s));
        let len = |i: usize| a.get(i).and_then(|s| parse_len(s, lctx));
        let ang = |i: usize| a.get(i).and_then(|s| parse_angle(s));
        match name.as_str() {
            "translate" => out.push(Tf::Translate(len(0)?, len(1).unwrap_or(Len::Px(0.0)))),
            "translatex" => out.push(Tf::Translate(len(0)?, Len::Px(0.0))),
            "translatey" => out.push(Tf::Translate(Len::Px(0.0), len(0)?)),
            "scale" => out.push(Tf::Scale(num(0)?, num(1).or(num(0))?)),
            "scalex" => out.push(Tf::Scale(num(0)?, 1.0)),
            "scaley" => out.push(Tf::Scale(1.0, num(0)?)),
            "rotate" | "rotatez" => out.push(Tf::Rotate(ang(0)?)),
            "skew" => out.push(Tf::Skew(ang(0)?, ang(1).unwrap_or(0.0))),
            "skewx" => out.push(Tf::Skew(ang(0)?, 0.0)),
            "skewy" => out.push(Tf::Skew(0.0, ang(0)?)),
            "matrix" if a.len() == 6 => {
                let mut m = [0.0; 6];
                for (i, slot) in m.iter_mut().enumerate() {
                    *slot = num(i)?;
                }
                out.push(Tf::Matrix(m));
            }
            _ => return None,
        }
    }
    Some(out)
}

fn parse_bg_image(v: &str, lctx: &LenCtx, current: Rgba) -> Option<BgImage> {
    let (name, args) = split_function(v)?;
    if name == "url" {
        let u = args.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        return Some(BgImage::Url(u.to_string()));
    }
    if gradient::is_gradient_fn(&name) {
        return gradient::parse_gradient(v, lctx, current).map(BgImage::Gradient);
    }
    crate::bgclip::parse_image_set(&name, args) // bgclip: image-set()
}

fn parse_bg_size(v: &str, lctx: &LenCtx) -> Option<BgSize> {
    let v = v.trim().to_ascii_lowercase();
    match v.as_str() {
        "cover" => return Some(BgSize::Cover),
        "contain" => return Some(BgSize::Contain),
        "auto" => return Some(BgSize::Auto),
        _ => {}
    }
    let t: Vec<&str> = v.split_whitespace().collect();
    match t.as_slice() {
        [a] => Some(BgSize::Explicit(parse_len(a, lctx)?, Len::Auto)),
        [a, b] => Some(BgSize::Explicit(parse_len(a, lctx)?, parse_len(b, lctx)?)),
        _ => None,
    }
}

fn parse_bg_repeat(v: &str) -> Option<(bool, bool)> {
    let t: Vec<String> = v.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
    match t.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["repeat"] => Some((true, true)),
        ["no-repeat"] => Some((false, false)),
        ["repeat-x"] => Some((true, false)),
        ["repeat-y"] => Some((false, true)),
        ["space"] | ["round"] => Some((true, true)),
        [a, b] => {
            let f = |x: &str| match x {
                "repeat" | "space" | "round" => Some(true),
                "no-repeat" => Some(false),
                _ => None,
            };
            Some((f(a)?, f(b)?))
        }
        _ => None,
    }
}

/// Puts spaces around top-level `/` so that `0 0/50px` tokenizes as `0 0 / 50px`.
fn space_slashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '/' if depth == 0 => {
                out.push_str(" / ");
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn apply_background_shorthand(s: &mut Style, value: &str, lctx: &LenCtx) {
    let layers = split_top(value, ',');
    let mut images = vec![];
    let mut sizes = vec![];
    let mut positions = vec![];
    let mut repeats = vec![];
    let mut color = Rgba::TRANSPARENT;
    for (li, layer) in layers.iter().enumerate() {
        let mut image: Option<BgImage> = None;
        let mut size = BgSize::Auto;
        let mut pos_toks: Vec<&str> = vec![];
        let mut size_toks: Vec<&str> = vec![];
        let mut repeat = (true, true);
        let mut in_size = false;
        let mut layer_color = None;
        let spaced = space_slashes(layer);
        for t in split_top(&spaced, ' ') {
            if t == "/" {
                in_size = true;
            } else if t.contains('(') && (t.starts_with("url(") || crate::bgclip::is_image_token(t) || gradient::is_gradient_fn(&t[..t.find('(').unwrap()].to_ascii_lowercase())) {
                image = parse_bg_image(t, lctx, s.color);
            } else if t.eq_ignore_ascii_case("none") {
            } else if let Some(r) = parse_bg_repeat(t) {
                repeat = r;
            } else if matches!(t.to_ascii_lowercase().as_str(), "scroll" | "fixed" | "local" | "border-box" | "padding-box" | "content-box" | "text") {
            } else if let Some(c) = parse_color(t, s.color) {
                layer_color = Some(c);
            } else if in_size {
                size_toks.push(t);
            } else {
                pos_toks.push(t);
            }
        }
        if li == layers.len() - 1 {
            color = layer_color.unwrap_or(Rgba::TRANSPARENT);
        }
        if !size_toks.is_empty() {
            size = parse_bg_size(&size_toks.join(" "), lctx).unwrap_or(BgSize::Auto);
        }
        let zero = (Len::Pct(0.0), Len::Pct(0.0));
        let pos = if pos_toks.is_empty() { zero } else { gradient::parse_position(&pos_toks.join(" "), lctx).unwrap_or(zero) };
        if let Some(img) = image {
            images.push(img);
            sizes.push(size);
            positions.push(pos);
            repeats.push(repeat);
        }
    }
    s.background_color = color;
    s.bg_images = images;
    s.bg_sizes = sizes;
    s.bg_positions = positions;
    s.bg_repeats = repeats;
    crate::bgclip::shorthand_ext(s, value, lctx); // bgclip:
}

fn apply(s: &mut Style, name: &str, value: &str, lctx: &LenCtx) {
    #[cfg(feature = "float")]
    if crate::float::apply(s, name, value, lctx) {
        return; // float:
    }
    // multicol: columns, column-*, break-*, orphans, widows (`gap` is only observed)
    #[cfg(feature = "multicol")]
    if crate::multicol::apply(s, name, value, lctx) {
        return;
    }
    // grid: grid-* properties, justify-items/self, place-*
    if crate::grid::apply(s, name, value, lctx) {
        return;
    }
    let v = value.trim();
    // fx: filter / backdrop-filter / clip-path / clip / mask*
    if crate::filter::apply_prop(s, name, v, lctx) {
        return;
    }
    let lv = v.to_ascii_lowercase();
    if crate::bgclip::apply_prop(s, name, v, lctx) {
        return; // bgclip:
    }
    let len = |x: &str| parse_len(x, lctx);
    #[cfg(feature = "css-extra")]
    if crate::cssx::apply(s, name, v, lctx) {
        return; // css-extra: overflow-clip-margin
    }
    if crate::borders::apply(s, name, v, lctx) {
        return; // borders: outline / border-image / 3D transforms / misc
    }
    match name {
        "display" => {
            s.display = match lv.as_str() {
                "flex" | "inline-flex" => Display::Flex,
                "none" => Display::None,
                "grid" | "inline-grid" => Display::Grid,
                "inline" => Display::Inline,
                "block" | "inline-block" | "-webkit-box" | "flow-root" | "list-item" | "table" | "contents" => Display::Block,
                _ => return,
            };
            s.inline_level = lv.starts_with("inline-");
        }
        "vertical-align" => {
            s.valign = match lv.as_str() {
                "baseline" => VA::Baseline,
                "sub" => VA::Sub,
                "super" => VA::Super,
                "top" => VA::Top,
                "bottom" => VA::Bottom,
                "text-top" => VA::TextTop,
                "text-bottom" => VA::TextBottom,
                "middle" => VA::Middle,
                _ => match len(v) {
                    Some(Len::Px(p)) => VA::Len(p),
                    Some(Len::Pct(p)) => VA::Pct(p),
                    _ => return,
                },
            }
        }
        "position" => {
            s.position = match lv.as_str() {
                "relative" | "sticky" => Position::Relative,
                "absolute" | "fixed" => Position::Absolute,
                "static" => Position::Static,
                _ => return,
            }
        }
        "top" | "right" | "bottom" | "left" => {
            if let Some(l) = len(v) {
                let i = ["top", "right", "bottom", "left"].iter().position(|n| *n == name).unwrap();
                s.inset[i] = l;
            }
        }
        "inset" => {
            if let Some(b) = parse_box4(v, len) {
                s.inset = b;
            }
        }
        "width" => set_len(&mut s.width, len(v)),
        "height" => set_len(&mut s.height, len(v)),
        "min-width" => set_len(&mut s.min_width, len(v)),
        "min-height" => set_len(&mut s.min_height, len(v)),
        "max-width" => {
            if lv == "none" {
                s.max_width = Len::Auto
            } else {
                set_len(&mut s.max_width, len(v))
            }
        }
        "max-height" => {
            if lv == "none" {
                s.max_height = Len::Auto
            } else {
                set_len(&mut s.max_height, len(v))
            }
        }
        "aspect-ratio" => {
            let r = if let Some((a, b)) = lv.split_once('/') { parse_number(a).zip(parse_number(b)).map(|(a, b)| a / b) } else { parse_number(&lv) };
            if lv == "auto" {
                s.aspect_ratio = None;
            } else if let Some(r) = r.filter(|r| *r > 0.0) {
                s.aspect_ratio = Some(r);
            }
        }
        "margin" => {
            if let Some(b) = parse_box4(v, len) {
                s.margin = b;
            }
        }
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
            if let Some(l) = len(v) {
                s.margin[side_index(name)] = l;
            }
        }
        "padding" => {
            if let Some(b) = parse_box4(v, |t| len(t).filter(|l| *l != Len::Auto)) {
                s.padding = b;
            }
        }
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
            if let Some(l) = len(v).filter(|l| *l != Len::Auto) {
                s.padding[side_index(name)] = l;
            }
        }
        "box-sizing" => match lv.as_str() {
            "border-box" => s.border_box = true,
            "content-box" => s.border_box = false,
            _ => {}
        },
        "border" => apply_border_shorthand(s, &[0, 1, 2, 3], v, lctx),
        "border-top" => apply_border_shorthand(s, &[0], v, lctx),
        "border-right" => apply_border_shorthand(s, &[1], v, lctx),
        "border-bottom" => apply_border_shorthand(s, &[2], v, lctx),
        "border-left" => apply_border_shorthand(s, &[3], v, lctx),
        "border-width" => {
            if let Some(b) = parse_box4(v, |t| parse_border_width(t, lctx)) {
                s.border_width = b;
            }
        }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            if let Some(w) = parse_border_width(v, lctx) {
                s.border_width[side_index(name)] = w;
            }
        }
        "border-style" => {
            if let Some(b) = parse_box4(v, parse_border_style) {
                s.border_style = b;
            }
        }
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            if let Some(st) = parse_border_style(v) {
                s.border_style[side_index(name)] = st;
            }
        }
        "border-color" => {
            let cur = s.color;
            if let Some(b) = parse_box4(v, |t| parse_color(t, cur)) {
                s.border_color = b;
            }
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            if let Some(c) = parse_color(v, s.color) {
                s.border_color[side_index(name)] = c;
            }
        }
        "border-radius" => {
            let (h, vv) = match v.split_once('/') {
                Some((a, b)) => (a, Some(b)),
                None => (v, None),
            };
            let hs = parse_box4(h, |t| parse_radius_value(t, lctx));
            let vs = vv.map(|b| parse_box4(b, |t| parse_radius_value(t, lctx)));
            if let Some(hs) = hs {
                let vs = match vs {
                    Some(Some(x)) => x,
                    Some(None) => return,
                    None => hs,
                };
                for i in 0..4 {
                    s.radius[i] = (hs[i], vs[i]);
                }
            }
        }
        "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => {
            let i = match name {
                "border-top-left-radius" => 0,
                "border-top-right-radius" => 1,
                "border-bottom-right-radius" => 2,
                _ => 3,
            };
            let t = split_top(v, ' ');
            let a = t.first().and_then(|x| parse_radius_value(x, lctx));
            let b = t.get(1).and_then(|x| parse_radius_value(x, lctx)).or(a);
            if let (Some(a), Some(b)) = (a, b) {
                s.radius[i] = (a, b);
            }
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            let toks: Vec<&str> = lv.split_whitespace().collect();
            let hidden = toks.iter().any(|t| matches!(*t, "hidden" | "clip" | "scroll" | "auto"));
            if !toks.is_empty() {
                s.overflow_hidden = hidden;
            }
        }
        "flex-direction" => {
            if let Some(d) = parse_flex_direction(&lv) {
                s.flex_direction = Some(d);
                s.flex_props_set = true;
            }
        }
        "flex-wrap" => {
            if let Some(w) = parse_flex_wrap(&lv) {
                s.flex_wrap = w;
                s.flex_props_set = true;
            }
        }
        "flex-flow" => {
            for t in lv.split_whitespace() {
                if let Some(d) = parse_flex_direction(t) {
                    s.flex_direction = Some(d);
                } else if let Some(w) = parse_flex_wrap(t) {
                    s.flex_wrap = w;
                }
            }
            s.flex_props_set = true;
        }
        "justify-content" => {
            if let Some(j) = parse_justify(&lv) {
                s.justify_content = Some(j);
                s.flex_props_set = true;
            }
        }
        "align-items" => {
            if let Some(a) = parse_align_items(&lv) {
                s.align_items = Some(a);
                s.flex_props_set = true;
            }
        }
        "align-self" => {
            if let Some(a) = parse_align_self(&lv) {
                s.align_self = a;
            }
        }
        "align-content" => {
            let c = match lv.as_str() {
                "flex-start" | "start" | "normal" => Some(AlignContent::FLEX_START),
                "flex-end" | "end" => Some(AlignContent::FLEX_END),
                "center" => Some(AlignContent::CENTER),
                "stretch" => Some(AlignContent::STRETCH),
                "space-between" => Some(AlignContent::SPACE_BETWEEN),
                "space-around" => Some(AlignContent::SPACE_AROUND),
                "space-evenly" => Some(AlignContent::SPACE_EVENLY),
                _ => None,
            };
            if c.is_some() {
                s.align_content = c;
                s.flex_props_set = true;
            }
        }
        "gap" | "grid-gap" => {
            let t = split_top(v, ' ');
            let a = t.first().and_then(|x| len(x)).filter(|l| *l != Len::Auto);
            let b = t.get(1).and_then(|x| len(x)).filter(|l| *l != Len::Auto).or(a);
            if let (Some(a), Some(b)) = (a, b) {
                s.gap = (a, b);
                s.flex_props_set = true;
            }
        }
        "row-gap" => {
            if let Some(l) = len(v).filter(|l| *l != Len::Auto) {
                s.gap.0 = l;
                s.flex_props_set = true;
            }
        }
        "column-gap" => {
            if let Some(l) = len(v).filter(|l| *l != Len::Auto) {
                s.gap.1 = l;
                s.flex_props_set = true;
            }
        }
        "flex" => apply_flex(s, &lv, lctx),
        "flex-grow" => {
            if let Some(n) = parse_number(&lv).filter(|n| *n >= 0.0) {
                s.flex_grow = n;
            }
        }
        "flex-shrink" => {
            if let Some(n) = parse_number(&lv).filter(|n| *n >= 0.0) {
                s.flex_shrink = n;
            }
        }
        "flex-basis" => set_len(&mut s.flex_basis, len(v)),
        "order" => {
            if let Some(n) = parse_number(&lv) {
                s.order = n as i32;
            }
        }
        "z-index" => {
            s.z_index = if lv == "auto" { None } else { parse_number(&lv).map(|n| n as i32) };
        }
        "opacity" => {
            let n = if let Some(p) = lv.strip_suffix('%') { parse_number(p).map(|n| n / 100.0) } else { parse_number(&lv) };
            if let Some(n) = n {
                s.opacity = n.clamp(0.0, 1.0);
            }
        }
        "visibility" => match lv.as_str() {
            "hidden" | "collapse" => s.visible = false,
            "visible" => s.visible = true,
            _ => {}
        },
        "color" => {
            if let Some(c) = parse_color(v, s.color) {
                s.color = c;
            }
        }
        "background-color" => {
            if let Some(c) = parse_color(v, s.color) {
                s.background_color = c;
            }
        }
        "background" => apply_background_shorthand(s, v, lctx),
        "background-image" => {
            let items = split_top(v, ',');
            let imgs: Vec<BgImage> = items.iter().filter_map(|i| parse_bg_image(i, lctx, s.color)).collect();
            if lv == "none" || !imgs.is_empty() {
                s.bg_images = imgs;
            }
        }
        "background-size" => {
            let sizes: Vec<BgSize> = split_top(v, ',').iter().filter_map(|i| parse_bg_size(i, lctx)).collect();
            if !sizes.is_empty() {
                s.bg_sizes = sizes;
            }
        }
        "background-position" => {
            let ps: Vec<(Len, Len)> = split_top(v, ',').iter().filter_map(|i| gradient::parse_position(i, lctx)).collect();
            if !ps.is_empty() {
                s.bg_positions = ps;
            }
        }
        "background-repeat" => {
            let rs: Vec<(bool, bool)> = split_top(v, ',').iter().filter_map(|i| parse_bg_repeat(i)).collect();
            if !rs.is_empty() {
                s.bg_repeats = rs;
            }
        }
        "box-shadow" => s.box_shadow = parse_shadows(v, lctx, s.color),
        "text-shadow" => s.text_shadow = Rc::new(parse_shadows(v, lctx, s.color)),
        "transform" => {
            if let Some(t) = parse_transform(v, lctx) {
                s.transform = t;
            }
        }
        "transform-origin" => {
            if let Some(p) = gradient::parse_position(v, lctx) {
                s.transform_origin = p;
            }
        }
        "object-fit" => {
            s.object_fit = match lv.as_str() {
                "fill" => ObjectFit::Fill,
                "contain" => ObjectFit::Contain,
                "cover" => ObjectFit::Cover,
                "none" => ObjectFit::None,
                "scale-down" => ObjectFit::ScaleDown,
                _ => return,
            }
        }
        "object-position" => {
            if let Some(p) = gradient::parse_position(v, lctx) {
                s.object_position = p;
            }
        }
        "font-family" => {
            let fams: Vec<String> =
                split_top(v, ',').iter().map(|f| f.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string()).filter(|f| !f.is_empty()).collect();
            if !fams.is_empty() {
                s.font_family = Rc::new(fams);
            }
        }
        "font-weight" => {
            s.font_weight = match lv.as_str() {
                "normal" => 400,
                "bold" => 700,
                "bolder" => (s.font_weight + 300).min(900),
                "lighter" => s.font_weight.saturating_sub(300).max(100),
                other => match parse_number(other) {
                    Some(n) if (1.0..=1000.0).contains(&n) => n as u16,
                    _ => return,
                },
            }
        }
        "font-style" => match lv.as_str() {
            "italic" | "oblique" => s.italic = true,
            "normal" => s.italic = false,
            _ => {}
        },
        "line-height" => {
            if lv == "normal" {
                s.line_height = LineHeight::Normal;
            } else if let Some(n) = parse_number(&lv) {
                s.line_height = LineHeight::Num(n);
            } else if let Some(p) = lv.strip_suffix('%').and_then(parse_number) {
                s.line_height = LineHeight::Px(s.font_size * p / 100.0);
            } else if let Some(px) = parse_px(&lv, lctx) {
                s.line_height = LineHeight::Px(px);
            }
        }
        "letter-spacing" => {
            if lv == "normal" {
                s.letter_spacing = 0.0;
            } else if let Some(px) = parse_px(&lv, lctx) {
                s.letter_spacing = px;
            }
        }
        "text-align" => {
            s.text_align = match lv.as_str() {
                "left" | "start" => TextAlign::Left,
                "right" | "end" => TextAlign::Right,
                "center" => TextAlign::Center,
                "justify" => TextAlign::Justify,
                _ => return,
            }
        }
        "text-transform" => {
            s.text_transform = match lv.as_str() {
                "none" => TextTransform::None,
                "uppercase" => TextTransform::Uppercase,
                "lowercase" => TextTransform::Lowercase,
                "capitalize" => TextTransform::Capitalize,
                _ => return,
            }
        }
        "text-decoration" | "text-decoration-line" => {
            crate::textfx::apply_deco(s, name, v, lctx); // textfx:
            if lv == "none" {
                s.text_deco = TextDeco::default();
            } else {
                let mut d = TextDeco::default();
                let mut any = false;
                for t in lv.split_whitespace() {
                    match t {
                        "underline" => {
                            d.underline = true;
                            any = true
                        }
                        "line-through" => {
                            d.line_through = true;
                            any = true
                        }
                        _ => {}
                    }
                }
                if any {
                    s.text_deco = d;
                }
            }
        }
        "white-space" => {
            s.white_space = match lv.as_str() {
                "normal" => WhiteSpace::Normal,
                "nowrap" => WhiteSpace::Nowrap,
                "pre" => WhiteSpace::Pre,
                "pre-wrap" | "break-spaces" => WhiteSpace::PreWrap,
                "pre-line" => WhiteSpace::PreLine,
                _ => return,
            }
        }
        "word-break" => {
            s.word_break = match lv.as_str() {
                "normal" | "keep-all" => WordBreak::Normal,
                "break-all" => WordBreak::BreakAll,
                "break-word" => WordBreak::BreakWord,
                _ => return,
            }
        }
        "overflow-wrap" | "word-wrap" => s.overflow_wrap_break = matches!(lv.as_str(), "break-word" | "anywhere"),
        "text-overflow" => s.text_ellipsis = lv.contains("ellipsis"),
        "line-clamp" | "-webkit-line-clamp" => {
            s.line_clamp = if lv == "none" { None } else { parse_number(&lv).filter(|n| *n >= 1.0).map(|n| n as usize) };
        }
        _ => {
            // unknown properties are ignored by design; textfx: typography extras
            crate::textfx::apply(s, name, v, lctx);
            #[cfg(feature = "text-extra")]
            crate::textx::apply(s, name, &lv, v, lctx); // text-extra:
        }
    }
}

fn set_len(slot: &mut Len, v: Option<Len>) {
    if let Some(v) = v {
        *slot = v;
    }
}

fn side_index(name: &str) -> usize {
    if name.contains("top") {
        0
    } else if name.contains("right") {
        1
    } else if name.contains("bottom") {
        2
    } else {
        3
    }
}

fn apply_flex(s: &mut Style, lv: &str, lctx: &LenCtx) {
    match lv {
        "none" => {
            s.flex_grow = 0.0;
            s.flex_shrink = 0.0;
            s.flex_basis = Len::Auto;
            return;
        }
        "auto" => {
            s.flex_grow = 1.0;
            s.flex_shrink = 1.0;
            s.flex_basis = Len::Auto;
            return;
        }
        "initial" => {
            s.flex_grow = 0.0;
            s.flex_shrink = 1.0;
            s.flex_basis = Len::Auto;
            return;
        }
        _ => {}
    }
    let toks: Vec<&str> = lv.split_whitespace().collect();
    let mut nums = vec![];
    let mut basis = None;
    for t in &toks {
        if let Some(n) = parse_number(t) {
            nums.push(n);
        } else if let Some(l) = parse_len(t, lctx) {
            basis = Some(l);
        } else {
            return;
        }
    }
    match nums.len() {
        0 => {
            if basis.is_none() {
                return;
            }
            s.flex_grow = 1.0;
            s.flex_shrink = 1.0;
        }
        1 => {
            s.flex_grow = nums[0];
            s.flex_shrink = 1.0;
            if basis.is_none() {
                basis = Some(Len::Pct(0.0));
            }
        }
        2 => {
            s.flex_grow = nums[0];
            s.flex_shrink = nums[1];
            if basis.is_none() {
                basis = Some(Len::Pct(0.0));
            }
        }
        _ => return,
    }
    if let Some(b) = basis {
        s.flex_basis = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html;

    fn compute(html_src: &str, css: &str) -> (Dom, Vec<Option<Rc<Style>>>) {
        let dom = html::parse(html_src);
        let sheet = parse_stylesheet(css);
        let cx = StyleCtx { dom: &dom, sheet: &sheet, vw: 1200.0, vh: 630.0, root_style: Style::default() };
        let styles = compute_all(&cx);
        (dom, styles)
    }

    fn first(dom: &Dom, tag: &str) -> NodeId {
        (0..dom.nodes.len()).find(|&i| dom.tag(i) == Some(tag)).unwrap()
    }

    #[test]
    fn cascade_order_and_inheritance() {
        let (dom, st) = compute("<div id=a class=c style='color:blue'><p>x</p></div>", "div{color:red;font-size:20px} .c{color:green} #a{margin:4px 8px}");
        let div = st[first(&dom, "div")].as_ref().unwrap();
        assert_eq!(div.color.b, 1.0); // inline wins
        assert_eq!(div.margin, [Len::Px(4.0), Len::Px(8.0), Len::Px(4.0), Len::Px(8.0)]);
        let p = st[first(&dom, "p")].as_ref().unwrap();
        assert_eq!(p.font_size, 20.0); // inherited
        assert_eq!(p.margin[0], Len::Px(16.0)); // UA
        assert_eq!(p.margin[1], Len::Px(0.0));
    }

    #[test]
    fn important_and_specificity() {
        let (dom, st) = compute("<p class=a id=b>x</p>", "p{color:red !important} #b{color:blue} .a{color:green}");
        assert_eq!(st[first(&dom, "p")].as_ref().unwrap().color.r, 1.0);
    }

    #[test]
    fn em_uses_own_font_size() {
        let (dom, st) = compute("<div style='padding:1em;font-size:10px'></div>", "");
        assert_eq!(st[first(&dom, "div")].as_ref().unwrap().padding[0], Len::Px(10.0));
    }

    #[test]
    fn shorthands() {
        let (dom, st) = compute(
            "<div style='border:2px solid #f00;border-radius:8px 4px / 2px;flex:1;background:linear-gradient(red,blue) no-repeat center / cover, #fff'></div>",
            "",
        );
        let s = st[first(&dom, "div")].as_ref().unwrap();
        assert_eq!(s.border_width, [2.0; 4]);
        assert_eq!(s.border_style[0], BorderStyle::Solid);
        assert_eq!(s.radius[0], (Len::Px(8.0), Len::Px(2.0)));
        assert_eq!(s.radius[1].0, Len::Px(4.0));
        assert_eq!((s.flex_grow, s.flex_shrink, s.flex_basis), (1.0, 1.0, Len::Pct(0.0)));
        assert_eq!(s.bg_images.len(), 1);
        assert_eq!(s.bg_sizes[0], BgSize::Cover);
        assert_eq!(s.background_color.r, 1.0); // final layer color #fff
    }

    #[test]
    fn custom_properties() {
        let (dom, st) = compute("<div style='--c:#00f;color:var(--c);width:var(--w,10px)'></div>", "");
        let s = st[first(&dom, "div")].as_ref().unwrap();
        assert_eq!(s.color.b, 1.0);
        assert_eq!(s.width, Len::Px(10.0));
    }

    #[test]
    fn invalid_values_are_ignored() {
        let (dom, st) = compute("<div style='width:banana;color:nope;unknown-prop:1;margin:1px 2px 3px 4px 5px'></div>", "");
        let s = st[first(&dom, "div")].as_ref().unwrap();
        assert_eq!(s.width, Len::Auto);
        assert_eq!(s.color, Rgba::BLACK);
        assert_eq!(s.margin[0], Len::Px(0.0));
    }

    #[test]
    fn transform_parse() {
        let l = LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 1.0, vh: 1.0 };
        let t = parse_transform("translate(10px, 50%) rotate(45deg) scale(2)", &l).unwrap();
        assert_eq!(t.len(), 3);
        assert!(parse_transform("wiggle(3)", &l).is_none());
    }
}
