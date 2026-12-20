//! CSS `filter` / `backdrop-filter` plus the property dispatcher for the effects family
//! (`clip-path`, legacy `clip`, `mask*`), which all live in one `Fx` bundle on the style.

use crate::clip::{self, ClipPath};
use crate::css::{LenCtx, Rgba, parse_angle, parse_number, parse_px, split_function, split_top};
use crate::mask::{self, MaskSpec};
use crate::shadow::{blur_alpha, blur_tint};
use crate::style::Style;
use std::rc::Rc;
use tiny_skia::{IntRect, Mask, Pixmap, PixmapPaint, Transform};

#[derive(Clone, Debug)]
pub enum FilterFn {
    /// Gaussian blur, standard deviation in CSS px.
    Blur(f32),
    /// 4x5 colour matrix (rows R, G, B, A; last column is the offset), applied to unpremultiplied sRGB.
    Matrix([f32; 20]),
    DropShadow { x: f32, y: f32, blur: f32, color: Rgba },
}

#[derive(Clone, Debug, Default)]
pub struct Fx {
    pub filter: Vec<FilterFn>,
    pub backdrop: Vec<FilterFn>,
    pub clip: Option<ClipPath>,
    pub legacy_clip: Option<ClipPath>,
    pub mask: MaskSpec,
}

impl Fx {
    pub fn active(&self) -> bool {
        !self.filter.is_empty() || !self.backdrop.is_empty() || self.clip.is_some() || self.legacy_clip.is_some() || !self.mask.is_empty()
    }
}

// ---------------------------------------------------------------------------------------------
// Property dispatch (called from style.rs `apply`)
// ---------------------------------------------------------------------------------------------

/// Handles the effects properties; returns true when `name` was one of them.
pub fn apply_prop(s: &mut Style, name: &str, value: &str, lctx: &LenCtx) -> bool {
    let n = name.strip_prefix("-webkit-").unwrap_or(name);
    if !(n == "filter" || n == "backdrop-filter" || n == "clip-path" || n == "clip" || n.starts_with("mask")) {
        return false;
    }
    let color = s.color;
    let fx = Rc::make_mut(s.fx.get_or_insert_with(|| Rc::new(Fx::default())));
    match n {
        "filter" => {
            if let Some(f) = parse_filters(value, lctx, color) {
                fx.filter = f;
            }
        }
        "backdrop-filter" => {
            if let Some(f) = parse_filters(value, lctx, color) {
                fx.backdrop = f;
            }
        }
        "clip-path" => {
            if let Ok(c) = clip::parse_clip_path(value, lctx) {
                fx.clip = c;
            }
        }
        "clip" => {
            if let Ok(c) = clip::parse_legacy_clip(value, lctx) {
                fx.legacy_clip = c;
            }
        }
        _ => mask::apply_prop(&mut fx.mask, n, value, lctx, name.starts_with("-webkit-")),
    }
    true
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

fn amount(arg: &str, default: f32) -> Option<f32> {
    let a = arg.trim();
    if a.is_empty() {
        return Some(default);
    }
    if let Some(p) = a.strip_suffix('%') {
        return parse_number(p).map(|v| v / 100.0);
    }
    parse_number(a)
}

/// `none` -> Some(empty). Invalid -> None (declaration ignored).
pub fn parse_filters(value: &str, ctx: &LenCtx, current: Rgba) -> Option<Vec<FilterFn>> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(vec![]);
    }
    let mut out = Vec::new();
    for t in split_top(v, ' ') {
        let (name, arg) = split_function(t)?;
        let arg = arg.trim();
        let f = match name.as_str() {
            "blur" => FilterFn::Blur(if arg.is_empty() { 0.0 } else { parse_px(arg, ctx)?.max(0.0) }),
            "brightness" => {
                let a = amount(arg, 1.0)?.max(0.0);
                FilterFn::Matrix(diag(a, a, a, 1.0, [0.0; 4]))
            }
            "contrast" => {
                let a = amount(arg, 1.0)?.max(0.0);
                let o = 0.5 - 0.5 * a;
                FilterFn::Matrix(diag(a, a, a, 1.0, [o, o, o, 0.0]))
            }
            "invert" => {
                let a = amount(arg, 1.0)?.clamp(0.0, 1.0);
                let k = 1.0 - 2.0 * a;
                FilterFn::Matrix(diag(k, k, k, 1.0, [a, a, a, 0.0]))
            }
            "opacity" => {
                let a = amount(arg, 1.0)?.clamp(0.0, 1.0);
                FilterFn::Matrix(diag(1.0, 1.0, 1.0, a, [0.0; 4]))
            }
            "grayscale" => {
                let a = 1.0 - amount(arg, 1.0)?.clamp(0.0, 1.0);
                #[rustfmt::skip]
                let m = [
                    0.2126 + 0.7874 * a, 0.7152 - 0.7152 * a, 0.0722 - 0.0722 * a, 0.0, 0.0,
                    0.2126 - 0.2126 * a, 0.7152 + 0.2848 * a, 0.0722 - 0.0722 * a, 0.0, 0.0,
                    0.2126 - 0.2126 * a, 0.7152 - 0.7152 * a, 0.0722 + 0.9278 * a, 0.0, 0.0,
                    0.0, 0.0, 0.0, 1.0, 0.0,
                ];
                FilterFn::Matrix(m)
            }
            "sepia" => {
                let a = 1.0 - amount(arg, 1.0)?.clamp(0.0, 1.0);
                #[rustfmt::skip]
                let m = [
                    0.393 + 0.607 * a, 0.769 - 0.769 * a, 0.189 - 0.189 * a, 0.0, 0.0,
                    0.349 - 0.349 * a, 0.686 + 0.314 * a, 0.168 - 0.168 * a, 0.0, 0.0,
                    0.272 - 0.272 * a, 0.534 - 0.534 * a, 0.131 + 0.869 * a, 0.0, 0.0,
                    0.0, 0.0, 0.0, 1.0, 0.0,
                ];
                FilterFn::Matrix(m)
            }
            "saturate" => {
                let s = amount(arg, 1.0)?.max(0.0);
                #[rustfmt::skip]
                let m = [
                    0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                    0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                    0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0, 0.0,
                    0.0, 0.0, 0.0, 1.0, 0.0,
                ];
                FilterFn::Matrix(m)
            }
            "hue-rotate" => {
                let a = if arg.is_empty() { 0.0 } else { parse_angle(arg)? };
                let (c, s) = (a.cos(), a.sin());
                #[rustfmt::skip]
                let m = [
                    0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.0, 0.0,
                    0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0.0, 0.0,
                    0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072, 0.0, 0.0,
                    0.0, 0.0, 0.0, 1.0, 0.0,
                ];
                FilterFn::Matrix(m)
            }
            "drop-shadow" => {
                let sh = crate::shadow::parse_shadows(arg, ctx, current);
                let sh = sh.first()?;
                FilterFn::DropShadow { x: sh.x, y: sh.y, blur: sh.blur, color: sh.color }
            }
            _ => return None, // url(#svg-filter) and unknown functions are not supported
        };
        out.push(f);
    }
    Some(out)
}

fn diag(r: f32, g: f32, b: f32, a: f32, off: [f32; 4]) -> [f32; 20] {
    #[rustfmt::skip]
    let m = [
        r, 0.0, 0.0, 0.0, off[0],
        0.0, g, 0.0, 0.0, off[1],
        0.0, 0.0, b, 0.0, off[2],
        0.0, 0.0, 0.0, a, off[3],
    ];
    m
}

// ---------------------------------------------------------------------------------------------
// Applying
// ---------------------------------------------------------------------------------------------

/// Extra CSS px the filter chain can paint around the element.
pub fn margin(filters: &[FilterFn]) -> f32 {
    filters
        .iter()
        .map(|f| match f {
            FilterFn::Blur(s) => s * 3.0,
            FilterFn::DropShadow { x, y, blur, .. } => x.abs().max(y.abs()) + blur * 1.5,
            FilterFn::Matrix(_) => 0.0,
        })
        .sum()
}

fn apply_matrix(pm: &mut Pixmap, m: &[f32; 20]) {
    let alpha_only = m[15] == 0.0 && m[16] == 0.0 && m[17] == 0.0 && m[19] == 0.0;
    for px in pm.data_mut().chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 && alpha_only {
            continue;
        }
        let af = a as f32 / 255.0;
        let (r, g, b) = if a == 0 { (0.0, 0.0, 0.0) } else { (px[0] as f32 / 255.0 / af, px[1] as f32 / 255.0 / af, px[2] as f32 / 255.0 / af) };
        let o = |i: usize| (m[i] * r + m[i + 1] * g + m[i + 2] * b + m[i + 3] * af + m[i + 4]).clamp(0.0, 1.0);
        let (nr, ng, nb, na) = (o(0), o(5), o(10), o(15));
        px[0] = (nr * na * 255.0 + 0.5) as u8;
        px[1] = (ng * na * 255.0 + 0.5) as u8;
        px[2] = (nb * na * 255.0 + 0.5) as u8;
        px[3] = (na * 255.0 + 0.5) as u8;
    }
}

fn blur_pixmap(pm: &mut Pixmap, sigma: f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let mut plane = vec![0u8; w * h];
    for c in 0..4 {
        for (d, px) in plane.iter_mut().zip(pm.data().chunks_exact(4)) {
            *d = px[c];
        }
        blur_alpha(&mut plane, w, h, sigma);
        for (d, px) in plane.iter().zip(pm.data_mut().chunks_exact_mut(4)) {
            px[c] = *d;
        }
    }
}

/// Runs the chain over `pm` (premultiplied RGBA). `scale` converts CSS px to device px.
pub fn apply_chain(pm: &mut Pixmap, filters: &[FilterFn], scale: f32) {
    for f in filters {
        match f {
            FilterFn::Blur(s) => blur_pixmap(pm, s * scale),
            FilterFn::Matrix(m) => apply_matrix(pm, m),
            FilterFn::DropShadow { x, y, blur, color } => {
                if color.a <= 0.0 {
                    continue;
                }
                let shadow = blur_tint(pm, blur / 2.0 * scale, *color);
                let Some(mut out) = Pixmap::new(pm.width(), pm.height()) else { continue };
                out.draw_pixmap((x * scale).round() as i32, (y * scale).round() as i32, shadow.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                out.draw_pixmap(0, 0, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                *pm = out;
            }
        }
    }
}

fn mirror(i: i64, n: i64) -> i64 {
    let p = 2 * n;
    let m = i.rem_euclid(p);
    if m < n { m } else { p - 1 - m }
}

/// `backdrop-filter`: filters the part of `target` inside `bounds` (device px) and writes it back through `cover`
/// (the border-box coverage mask, canvas sized). The edges are mirrored before blurring, like Chrome.
pub fn apply_backdrop(target: &mut Pixmap, bounds: (i32, i32, u32, u32), filters: &[FilterFn], scale: f32, cover: &Mask) {
    let (bx, by, bw, bh) = bounds;
    let (cw, ch) = (target.width() as i32, target.height() as i32);
    let (x0, y0, x1, y1) = (bx.max(0), by.max(0), (bx + bw as i32).min(cw), (by + bh as i32).min(ch));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let pad = (margin(filters) * scale).ceil().min(4096.0) as usize;
    let (pw, ph) = (w + 2 * pad, h + 2 * pad);
    let Some(mut work) = Pixmap::new(pw as u32, ph as u32) else { return };
    {
        let src = target.data();
        let dst = work.data_mut();
        for y in 0..ph {
            let sy = y0 as i64 + mirror(y as i64 - pad as i64, h as i64);
            for x in 0..pw {
                let sx = x0 as i64 + mirror(x as i64 - pad as i64, w as i64);
                let s = ((sy * cw as i64 + sx) * 4) as usize;
                let d = (y * pw + x) * 4;
                dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
            }
        }
    }
    apply_chain(&mut work, filters, scale);
    let rect = IntRect::from_xywh(pad as i32, pad as i32, w as u32, h as u32);
    let Some(rect) = rect else { return };
    let Some(res) = work.clone_rect(rect) else { return };
    let cov = cover.data();
    let dst = target.data_mut();
    for y in 0..h {
        for x in 0..w {
            let ti = (y0 as usize + y) * cw as usize + x0 as usize + x;
            let c = cov[ti] as u32;
            if c == 0 {
                continue;
            }
            let s = &res.data()[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let d = &mut dst[ti * 4..ti * 4 + 4];
            for k in 0..4 {
                d[k] = ((d[k] as u32 * (255 - c) + s[k] as u32 * c + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 100.0, vh: 100.0 }
    }

    #[test]
    fn parses_chain() {
        let f = parse_filters("blur(4px) brightness(120%) drop-shadow(2px 2px 4px rgba(0,0,0,.5)) hue-rotate(90deg)", &ctx(), Rgba::BLACK).unwrap();
        assert_eq!(f.len(), 4);
        assert!(parse_filters("url(#x)", &ctx(), Rgba::BLACK).is_none());
        assert!(parse_filters("none", &ctx(), Rgba::BLACK).unwrap().is_empty());
    }

    #[test]
    fn invert_white() {
        let mut pm = Pixmap::new(1, 1).unwrap();
        pm.data_mut().copy_from_slice(&[255, 255, 255, 255]);
        let f = parse_filters("invert(1)", &ctx(), Rgba::BLACK).unwrap();
        apply_chain(&mut pm, &f, 1.0);
        assert_eq!(pm.data(), &[0, 0, 0, 255]);
    }
}
