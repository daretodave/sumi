//! Typography extras: `text-wrap: balance`, `-webkit-text-stroke`, `paint-order`, full `text-decoration`
//! (overline, styles, color, thickness, underline offset), `font-feature-settings` / `font-variant-*` /
//! `font-kerning`. State lives in [`TextFx`], stored on `Style` and `RunStyle`.

use crate::css::{LenCtx, Rgba, parse_color, parse_px, split_top};
use crate::style::Style;
use cosmic_text::{Feature, FeatureTag, FontFeatures};
use std::rc::Rc;
use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DecoStyle {
    #[default]
    Solid,
    Double,
    Dotted,
    Dashed,
    Wavy,
}

#[derive(Clone, Debug, Default)]
pub struct TextFx {
    pub balance: bool,
    pub overline: bool,
    pub deco_style: DecoStyle,
    /// None = currentcolor.
    pub deco_color: Option<Rgba>,
    /// None = auto (font metrics).
    pub deco_thickness: Option<f32>,
    /// Distance of the underline below the baseline.
    pub underline_offset: Option<f32>,
    pub stroke_w: f32,
    pub stroke_color: Option<Rgba>,
    pub stroke_first: bool,
    /// (OpenType tag, value) in application order.
    pub features: Rc<Vec<([u8; 4], u32)>>,
}

impl TextFx {
    /// Whether decorations need the detailed painter instead of the plain solid one.
    pub fn custom_deco(&self) -> bool {
        self.overline || self.deco_style != DecoStyle::Solid || self.deco_color.is_some() || self.deco_thickness.is_some() || self.underline_offset.is_some()
    }

    pub fn font_features(&self) -> Option<FontFeatures> {
        if self.features.is_empty() {
            return None;
        }
        let mut f = FontFeatures::new();
        f.features = self.features.iter().map(|(t, v)| Feature { tag: FeatureTag::new(t), value: *v }).collect();
        Some(f)
    }

    fn set_feature(&mut self, tag: &[u8; 4], v: u32) {
        let mut list = (*self.features).clone();
        list.retain(|(t, _)| t != tag);
        list.push((*tag, v));
        self.features = Rc::new(list);
    }
}

/// Hook for the property cascade; returns true when `name` was handled.
pub fn apply(s: &mut Style, name: &str, v: &str, lctx: &LenCtx) -> bool {
    let lv = v.trim().to_ascii_lowercase();
    match name {
        "text-wrap" | "text-wrap-mode" | "text-wrap-style" => {
            let t: Vec<&str> = lv.split_whitespace().collect();
            if t.contains(&"balance") {
                s.tfx.balance = true;
            } else if t.iter().any(|x| matches!(*x, "wrap" | "stable" | "pretty" | "auto")) {
                s.tfx.balance = false;
            }
            if t.contains(&"nowrap") {
                s.tfx.balance = false;
                s.white_space = crate::style::WhiteSpace::Nowrap;
            }
        }
        "-webkit-text-stroke" => {
            s.tfx.stroke_w = 0.0;
            s.tfx.stroke_color = None;
            for t in split_top(v, ' ') {
                if let Some(w) = stroke_width(t, lctx) {
                    s.tfx.stroke_w = w;
                } else if let Some(c) = parse_color(t, s.color) {
                    s.tfx.stroke_color = Some(c);
                }
            }
        }
        "-webkit-text-stroke-width" => s.tfx.stroke_w = stroke_width(&lv, lctx).unwrap_or(0.0),
        "-webkit-text-stroke-color" => s.tfx.stroke_color = parse_color(v.trim(), s.color),
        "paint-order" => {
            let t: Vec<&str> = lv.split_whitespace().collect();
            s.tfx.stroke_first = match (t.iter().position(|x| *x == "stroke"), t.iter().position(|x| *x == "fill")) {
                (Some(a), Some(b)) => a < b,
                (Some(_), None) => true,
                _ => false,
            };
        }
        "text-decoration-style" => s.tfx.deco_style = deco_style(&lv).unwrap_or_default(),
        "text-decoration-color" => s.tfx.deco_color = parse_color(v.trim(), s.color),
        "text-decoration-thickness" => s.tfx.deco_thickness = parse_px(&lv, lctx).filter(|p| *p > 0.0),
        "text-underline-offset" => s.tfx.underline_offset = parse_px(&lv, lctx),
        "font-kerning" => {
            if lv == "none" {
                s.tfx.set_feature(b"kern", 0)
            } else {
                s.tfx.set_feature(b"kern", 1)
            }
        }
        "font-feature-settings" => {
            if lv == "normal" {
                s.tfx.features = Rc::new(vec![]);
            }
            for item in split_top(v, ',') {
                let mut it = item.split_whitespace();
                let Some(tag) = it.next().map(|t| t.trim_matches(|c| c == '"' || c == '\'')) else { continue };
                if tag.len() != 4 || !tag.is_ascii() {
                    continue;
                }
                let val = match it.next().map(|x| x.to_ascii_lowercase()).as_deref() {
                    None | Some("on") => 1,
                    Some("off") => 0,
                    Some(n) => n.parse().unwrap_or(1),
                };
                s.tfx.set_feature(tag.as_bytes().try_into().unwrap(), val);
            }
        }
        "font-variant" | "font-variant-numeric" | "font-variant-ligatures" | "font-variant-caps" | "font-variant-east-asian" | "font-variant-alternates" => {
            for t in lv.split_whitespace() {
                variant_token(&mut s.tfx, t);
            }
        }
        _ => return false,
    }
    true
}

fn variant_token(fx: &mut TextFx, t: &str) {
    let on: &[&[u8; 4]] = match t {
        "tabular-nums" => &[b"tnum"],
        "proportional-nums" => &[b"pnum"],
        "oldstyle-nums" => &[b"onum"],
        "lining-nums" => &[b"lnum"],
        "slashed-zero" => &[b"zero"],
        "diagonal-fractions" | "stacked-fractions" => &[b"frac"],
        "ordinal" => &[b"ordn"],
        "small-caps" => &[b"smcp"],
        "all-small-caps" => &[b"smcp", b"c2sc"],
        "petite-caps" => &[b"pcap"],
        "titling-caps" => &[b"titl"],
        "unicase" => &[b"unic"],
        "common-ligatures" => &[b"liga", b"clig"],
        "discretionary-ligatures" => &[b"dlig"],
        "historical-ligatures" => &[b"hlig"],
        "contextual" => &[b"calt"],
        "jis78" => &[b"jp78"],
        "jis83" => &[b"jp83"],
        "jis90" => &[b"jp90"],
        "jis04" => &[b"jp04"],
        "full-width" => &[b"fwid"],
        "proportional-width" => &[b"pwid"],
        "ruby" => &[b"ruby"],
        _ => &[],
    };
    for tag in on {
        fx.set_feature(tag, 1);
    }
    let off: &[&[u8; 4]] = match t {
        "no-common-ligatures" => &[b"liga", b"clig"],
        "no-discretionary-ligatures" => &[b"dlig"],
        "no-historical-ligatures" => &[b"hlig"],
        "no-contextual" => &[b"calt"],
        "none" => &[b"liga", b"clig", b"calt"],
        _ => &[],
    };
    for tag in off {
        fx.set_feature(tag, 0);
    }
    if t == "normal" {
        fx.features = Rc::new(vec![]);
    }
}

fn stroke_width(t: &str, lctx: &LenCtx) -> Option<f32> {
    match t {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        _ => parse_px(t, lctx).filter(|w| *w >= 0.0),
    }
}

fn deco_style(t: &str) -> Option<DecoStyle> {
    Some(match t {
        "solid" => DecoStyle::Solid,
        "double" => DecoStyle::Double,
        "dotted" => DecoStyle::Dotted,
        "dashed" => DecoStyle::Dashed,
        "wavy" => DecoStyle::Wavy,
        _ => return None,
    })
}

/// Called from the `text-decoration` / `text-decoration-line` handler before the existing line parsing: picks up the
/// overline flag and the style/color/thickness parts of the shorthand.
pub fn apply_deco(s: &mut Style, name: &str, v: &str, lctx: &LenCtx) {
    let lv = v.trim().to_ascii_lowercase();
    if lv == "none" {
        s.tfx.overline = false;
        return;
    }
    let toks = split_top(v, ' ');
    // `text-decoration-line` (no shorthand) only changes the line flags.
    s.tfx.overline = lv.split_whitespace().any(|t| t == "overline");
    if name != "text-decoration" {
        return;
    }
    s.tfx.deco_style = DecoStyle::Solid;
    s.tfx.deco_color = None;
    s.tfx.deco_thickness = None;
    for t in toks {
        let l = t.to_ascii_lowercase();
        if let Some(st) = deco_style(&l) {
            s.tfx.deco_style = st;
        } else if matches!(l.as_str(), "underline" | "overline" | "line-through" | "blink" | "from-font" | "auto") {
        } else if let Some(px) = parse_px(&l, lctx).filter(|p| *p > 0.0) {
            s.tfx.deco_thickness = Some(px);
        } else if let Some(c) = parse_color(t, s.color) {
            s.tfx.deco_color = Some(c);
        }
    }
}

fn paint_of(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.to_skia());
    p.anti_alias = true;
    p
}

pub struct DecoGeom {
    pub x0: f32,
    pub x1: f32,
    pub baseline: f32,
    pub size: f32,
    pub color: Rgba,
    /// Font metrics in em: underline offset, strikeout offset, thickness.
    pub metrics: (f32, f32, f32),
    pub underline: bool,
    pub line_through: bool,
    pub overline: bool,
}

/// Paints the decoration lines of one run segment honoring style/color/thickness/offset.
pub fn paint_deco(target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, fx: &TextFx, g: &DecoGeom) {
    let (uo, so, st) = g.metrics;
    let thick = fx.deco_thickness.unwrap_or((st * g.size).max(1.0));
    let color = fx.deco_color.unwrap_or(g.color);
    let paint = paint_of(color);
    let mut line = |center: f32| {
        let w = g.x1 - g.x0;
        if w <= 0.0 {
            return;
        }
        let mut stroke = Stroke { width: thick, ..Stroke::default() };
        let mut pb = PathBuilder::new();
        match fx.deco_style {
            DecoStyle::Solid => {
                if let Some(r) = tiny_skia::Rect::from_xywh(g.x0, center - thick / 2.0, w, thick) {
                    pb.push_rect(r);
                }
            }
            DecoStyle::Double => {
                for top in [center - thick / 2.0, center + thick * 1.5] {
                    if let Some(r) = tiny_skia::Rect::from_xywh(g.x0, top, w, thick) {
                        pb.push_rect(r);
                    }
                }
            }
            DecoStyle::Dotted => {
                stroke.line_cap = tiny_skia::LineCap::Round;
                stroke.dash = tiny_skia::StrokeDash::new(vec![0.01, thick * 2.0], 0.0);
                pb.move_to(g.x0 + thick / 2.0, center);
                pb.line_to(g.x1, center);
            }
            DecoStyle::Dashed => {
                stroke.dash = tiny_skia::StrokeDash::new(vec![thick * 3.0, thick * 2.0], 0.0);
                pb.move_to(g.x0, center);
                pb.line_to(g.x1, center);
            }
            DecoStyle::Wavy => {
                let amp = thick.max(1.0);
                let half = (thick * 2.0).max(2.0);
                let mut x = g.x0;
                let mut up = true;
                pb.move_to(x, center);
                while x < g.x1 {
                    let nx = (x + half).min(g.x1);
                    let cy = if up { center - amp } else { center + amp };
                    pb.quad_to((x + nx) / 2.0, cy * 2.0 - center, nx, center);
                    x = nx;
                    up = !up;
                }
            }
        }
        let Some(path) = pb.finish() else { return };
        if matches!(fx.deco_style, DecoStyle::Solid | DecoStyle::Double) {
            target.fill_path(&path, &paint, FillRule::Winding, ts, clip);
        } else {
            target.stroke_path(&path, &paint, &stroke, ts, clip);
        }
    };
    if g.underline {
        let c = match fx.underline_offset {
            Some(o) => g.baseline + o + thick / 2.0,
            None => g.baseline - uo * g.size - thick / 2.0,
        };
        line(c);
    }
    if g.overline {
        line(g.baseline - 0.969 * g.size + thick / 2.0);
    }
    if g.line_through {
        line(g.baseline - so * g.size - thick / 2.0);
    }
}

/// Strokes a glyph outline for `-webkit-text-stroke`.
pub fn stroke_glyph(target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, path: &tiny_skia::Path, fx: &TextFx, run_color: Rgba) {
    let c = fx.stroke_color.unwrap_or(run_color);
    let stroke = Stroke { width: fx.stroke_w, ..Stroke::default() };
    target.stroke_path(path, &paint_of(c), &stroke, ts, clip);
}
