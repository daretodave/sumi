//! bgclip: `background-clip` (incl. `text`), `background-origin`, 3/4-value background positions, `space`/`round` repeat,
//! `background-blend-mode`, `mix-blend-mode`, `isolation`, `image-set()` and conic gradients (painting side).
//!
//! The base painter (`paint.rs`) keeps handling plain backgrounds; styles that use any of these features carry a non-empty
//! `Style::bg_ext` (or a conic gradient) and are routed to [`Painter::paint_background_ext`].

use crate::css::{LenCtx, Len, Rgba, parse_color, parse_px, split_top};
use crate::gradient::{self, Gradient};
use crate::layout::BoxKind;
use crate::paint::{Painter, Radii, mask_from_path, rect_path, rrect_path, shrink_radii, solid};
use crate::style::*;
use tiny_skia::{BlendMode, FillRule, FilterQuality, Mask, Paint, Pattern, Pixmap, PixmapPaint, Shader, SpreadMode, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgBox {
    Border,
    Padding,
    Content,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepKind {
    Normal,
    Space,
    Round,
}

/// Per-layer extras that the base `Style` background vectors do not carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BgExt {
    pub clip: BgBox,
    pub origin: BgBox,
    pub blend: BlendMode,
    pub rep: (RepKind, RepKind),
    /// Pixel offset added to the resolved position (`right 10px bottom 20px`).
    pub off: (f32, f32),
}

impl Default for BgExt {
    fn default() -> Self {
        BgExt { clip: BgBox::Border, origin: BgBox::Padding, blend: BlendMode::SourceOver, rep: (RepKind::Normal, RepKind::Normal), off: (0.0, 0.0) }
    }
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

pub fn parse_blend(v: &str) -> Option<BlendMode> {
    Some(match v.trim().to_ascii_lowercase().as_str() {
        "normal" => BlendMode::SourceOver,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        "plus-lighter" => BlendMode::Plus,
        _ => return None,
    })
}

fn parse_box(v: &str, allow_text: bool) -> Option<BgBox> {
    Some(match v.trim().to_ascii_lowercase().as_str() {
        "border-box" => BgBox::Border,
        "padding-box" => BgBox::Padding,
        "content-box" => BgBox::Content,
        "text" if allow_text => BgBox::Text,
        _ => return None,
    })
}

fn parse_rep(v: &str) -> Option<((bool, bool), (RepKind, RepKind))> {
    let k = |x: &str| -> Option<(bool, RepKind)> {
        Some(match x {
            "repeat" => (true, RepKind::Normal),
            "no-repeat" => (false, RepKind::Normal),
            "space" => (true, RepKind::Space),
            "round" => (true, RepKind::Round),
            _ => return None,
        })
    };
    let t: Vec<String> = v.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
    match t.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["repeat-x"] => Some(((true, false), (RepKind::Normal, RepKind::Normal))),
        ["repeat-y"] => Some(((false, true), (RepKind::Normal, RepKind::Normal))),
        [a] => {
            let (r, kd) = k(a)?;
            Some(((r, r), (kd, kd)))
        }
        [a, b] => {
            let (ra, ka) = k(a)?;
            let (rb, kb) = k(b)?;
            Some(((ra, rb), (ka, kb)))
        }
        _ => None,
    }
}

/// `<position>` with 1 to 4 components including edge offsets: ((x, y), (dx px, dy px)).
pub fn parse_position_off(s: &str, ctx: &LenCtx) -> Option<((Len, Len), (f32, f32))> {
    let toks: Vec<String> = s.split_whitespace().map(|t| t.to_ascii_lowercase()).collect();
    let is_kw = |t: &str| matches!(t, "left" | "right" | "top" | "bottom" | "center");
    let mut x: Option<(Len, f32)> = None;
    let mut y: Option<(Len, f32)> = None;
    let mut centers = 0;
    let mut i = 0;
    while i < toks.len() {
        let kw = toks[i].as_str();
        if !is_kw(kw) {
            return None;
        }
        if kw == "center" {
            centers += 1;
            i += 1;
            continue;
        }
        let mut off = 0.0;
        if let Some(nt) = toks.get(i + 1).filter(|t| !is_kw(t)) {
            off = parse_px(nt, ctx)?;
            i += 1;
        }
        let (slot, v) = match kw {
            "left" => (&mut x, (Len::Pct(0.0), off)),
            "right" => (&mut x, (Len::Pct(100.0), -off)),
            "top" => (&mut y, (Len::Pct(0.0), off)),
            _ => (&mut y, (Len::Pct(100.0), -off)),
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(v);
        i += 1;
    }
    for _ in 0..centers {
        let c = Some((Len::Pct(50.0), 0.0));
        if x.is_none() {
            x = c;
        } else if y.is_none() {
            y = c;
        }
    }
    let (x, y) = (x.unwrap_or((Len::Pct(50.0), 0.0)), y.unwrap_or((Len::Pct(50.0), 0.0)));
    Some(((x.0, y.0), (x.1, y.1)))
}

/// `image-set()` / `-webkit-image-set()` / `image()`: first candidate only.
pub fn parse_image_set(name: &str, args: &str) -> Option<BgImage> {
    if !matches!(name, "image-set" | "-webkit-image-set") {
        return None;
    }
    let first = split_top(args, ',').into_iter().next()?.trim().to_string();
    let tok = split_top(&first, ' ').into_iter().next()?;
    let u = if let Some((n, a)) = crate::css::split_function(tok) {
        if n != "url" {
            return None;
        }
        a.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string()
    } else {
        tok.trim_matches(|c| c == '"' || c == '\'').to_string()
    };
    Some(BgImage::Url(u))
}

pub fn is_image_token(t: &str) -> bool {
    t.contains('(') && {
        let n = t[..t.find('(').unwrap()].to_ascii_lowercase();
        n == "image-set" || n == "-webkit-image-set"
    }
}

fn ensure(s: &mut Style, n: usize) {
    while s.bg_ext.len() < n.max(1) {
        s.bg_ext.push(BgExt::default());
    }
}

fn normalize(s: &mut Style) {
    if s.bg_ext.iter().all(|e| *e == BgExt::default()) {
        s.bg_ext.clear();
    }
}

fn set_each<T: Copy>(s: &mut Style, vals: &[T], f: impl Fn(&mut BgExt, T)) {
    if vals.is_empty() {
        return;
    }
    ensure(s, vals.len().max(s.bg_images.len()));
    let n = s.bg_ext.len();
    for i in 0..n {
        f(&mut s.bg_ext[i], vals[i % vals.len()]);
    }
    normalize(s);
}

/// Handles the properties of this module; returns true when the declaration was consumed.
pub fn apply_prop(s: &mut Style, name: &str, v: &str, lctx: &LenCtx) -> bool {
    match name {
        "mix-blend-mode" => {
            if let Some(b) = parse_blend(v) {
                s.mix_blend = b;
            }
            true
        }
        "isolation" => {
            s.isolate = v.trim().eq_ignore_ascii_case("isolate");
            true
        }
        "background-attachment" => true,
        "-webkit-text-fill-color" => {
            if let Some(c) = parse_color(v, s.color) {
                s.color = c;
            }
            true
        }
        "background-clip" | "-webkit-background-clip" => {
            let vals: Vec<BgBox> = split_top(v, ',').iter().filter_map(|x| parse_box(x, true)).collect();
            set_each(s, &vals, |e, b| e.clip = b);
            true
        }
        "background-origin" => {
            let vals: Vec<BgBox> = split_top(v, ',').iter().filter_map(|x| parse_box(x, false)).collect();
            set_each(s, &vals, |e, b| e.origin = b);
            true
        }
        "background-blend-mode" => {
            let vals: Vec<BlendMode> = split_top(v, ',').iter().filter_map(|x| parse_blend(x)).collect();
            set_each(s, &vals, |e, b| e.blend = b);
            true
        }
        "background-position" => {
            let layers = split_top(v, ',');
            if !layers.iter().any(|l| l.split_whitespace().count() >= 3) {
                for e in s.bg_ext.iter_mut() {
                    e.off = (0.0, 0.0);
                }
                normalize(s);
                return false;
            }
            let parsed: Vec<((Len, Len), (f32, f32))> = layers.iter().filter_map(|l| parse_position_off(l, lctx)).collect();
            if parsed.is_empty() {
                return true;
            }
            s.bg_positions = parsed.iter().map(|p| p.0).collect();
            let offs: Vec<(f32, f32)> = parsed.iter().map(|p| p.1).collect();
            set_each(s, &offs, |e, o| e.off = o);
            true
        }
        "background-repeat" => {
            let parsed: Vec<_> = split_top(v, ',').iter().filter_map(|l| parse_rep(l)).collect();
            if !parsed.iter().any(|p| p.1 != (RepKind::Normal, RepKind::Normal)) {
                for e in s.bg_ext.iter_mut() {
                    e.rep = (RepKind::Normal, RepKind::Normal);
                }
                normalize(s);
                return false;
            }
            s.bg_repeats = parsed.iter().map(|p| p.0).collect();
            let kinds: Vec<(RepKind, RepKind)> = parsed.iter().map(|p| p.1).collect();
            set_each(s, &kinds, |e, k| e.rep = k);
            true
        }
        _ => false,
    }
}

/// Called after the `background` shorthand was applied: derives the per-layer extras from the same text.
pub fn shorthand_ext(s: &mut Style, value: &str, lctx: &LenCtx) {
    let mut exts = vec![];
    for layer in split_top(value, ',') {
        let spaced = {
            let mut o = String::new();
            let mut d = 0;
            for c in layer.chars() {
                match c {
                    '(' => d += 1,
                    ')' => d -= 1,
                    '/' if d == 0 => {
                        o.push_str(" / ");
                        continue;
                    }
                    _ => {}
                }
                o.push(c);
            }
            o
        };
        let toks = split_top(&spaced, ' ');
        let has_image = toks.iter().any(|t| {
            t.contains('(') && {
                let n = t[..t.find('(').unwrap()].to_ascii_lowercase();
                n == "url" || n.ends_with("gradient") || n == "image-set" || n == "-webkit-image-set"
            }
        });
        if !has_image {
            continue;
        }
        let mut e = BgExt::default();
        let mut boxes: Vec<BgBox> = vec![];
        let mut pos: Vec<&str> = vec![];
        let mut in_size = false;
        let mut rep_toks: Vec<&str> = vec![];
        for t in toks {
            if t == "/" {
                in_size = true;
            } else if t.contains('(') && !t.starts_with("rgb") && !t.starts_with("hsl") {
                // image / color function
            } else if let Some(b) = parse_box(t, true) {
                boxes.push(b);
            } else if parse_rep(t).is_some() {
                rep_toks.push(t);
            } else if in_size || parse_color(t, Rgba::BLACK).is_some() || matches!(t.to_ascii_lowercase().as_str(), "scroll" | "fixed" | "local" | "none" | "auto") {
            } else {
                pos.push(t);
            }
        }
        if let Some((_, k)) = parse_rep(&rep_toks.join(" ")) {
            e.rep = k;
        }
        match boxes.as_slice() {
            [a] => {
                e.clip = *a;
                e.origin = if *a == BgBox::Text { BgBox::Padding } else { *a };
            }
            [a, b, ..] => {
                e.origin = *a;
                e.clip = *b;
            }
            _ => {}
        }
        let idx = exts.len();
        if pos.len() >= 3 && let Some((p, off)) = parse_position_off(&pos.join(" "), lctx) {
            if let Some(slot) = s.bg_positions.get_mut(idx) {
                *slot = p;
            }
            e.off = off;
        }
        exts.push(e);
    }
    s.bg_ext = exts;
    normalize(s);
}

/// True when the style needs the extended background painter.
pub fn wants_ext(s: &Style) -> bool {
    !s.bg_ext.is_empty() || s.bg_images.iter().any(|i| matches!(i, BgImage::Gradient(Gradient::Conic { .. })))
}

// ---------------------------------------------------------------------------------------------
// Painting
// ---------------------------------------------------------------------------------------------

type Rect4 = (f32, f32, f32, f32);

/// Tile origins along both axes (and the possibly adjusted tile size for `round`).
#[allow(clippy::too_many_arguments)]
fn layout_tiles(area: Rect4, tw: f32, th: f32, pos: (Len, Len), off: (f32, f32), rep: (bool, bool), kinds: (RepKind, RepKind), w: f32, h: f32) -> (f32, f32, Vec<(f32, f32)>) {
    let axis = |a0: f32, alen: f32, t: f32, p: Len, off: f32, repeat: bool, kind: RepKind, limit: f32| -> (f32, Vec<f32>) {
        let mut t = t;
        if repeat && kind == RepKind::Round && alen > 0.0 {
            t = alen / (alen / t).round().max(1.0);
        }
        let o = a0 + p.resolve(alen - t).unwrap_or(0.0) + off;
        if !repeat {
            return (t, vec![o]);
        }
        if kind == RepKind::Space {
            let n = (alen / t + 1e-4).floor();
            if n >= 2.0 {
                let gap = (alen - n * t) / (n - 1.0);
                return (t, (0..n as usize).map(|k| a0 + k as f32 * (t + gap)).collect());
            }
            return (t, vec![o]);
        }
        let mut v = vec![];
        let mut p = o - ((o / t).ceil()) * t;
        while p < limit && v.len() < 20000 {
            if p + t > 0.0 {
                v.push(p);
            }
            p += t;
        }
        (t, v)
    };
    let (tw, xs) = axis(area.0, area.2, tw, pos.0, off.0, rep.0, kinds.0, w);
    let (th, ys) = axis(area.1, area.3, th, pos.1, off.1, rep.1, kinds.1, h);
    let mut out = Vec::with_capacity(xs.len() * ys.len());
    for &y in &ys {
        for &x in &xs {
            if out.len() < 40000 {
                out.push((x, y));
            }
        }
    }
    (tw, th, out)
}

fn mul_alpha(pm: &mut Pixmap, mask: &Pixmap) {
    for (d, m) in pm.data_mut().chunks_exact_mut(4).zip(mask.data().chunks_exact(4)) {
        let a = m[3] as u32;
        for c in d.iter_mut() {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}

impl Painter<'_> {
    /// Background painting for styles that use clip/origin/blend/space/round/conic (see module docs).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_background_ext(&mut self, idx: usize, s: &Style, w: f32, h: f32, border: [f32; 4], padding: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        let (tw, th) = (target.width(), target.height());
        let n = s.bg_images.len();
        let ext_at = |i: usize| if s.bg_ext.is_empty() { BgExt::default() } else { s.bg_ext[i % s.bg_ext.len()] };
        let color_ext = ext_at(n.saturating_sub(1));
        let any_blend = (0..n).any(|i| ext_at(i).blend != BlendMode::SourceOver);
        let any_text = (s.background_color.a > 0.0 && color_ext.clip == BgBox::Text) || (0..n).any(|i| ext_at(i).clip == BgBox::Text);
        let pad_rect: Rect4 = (border[3], border[0], (w - border[1] - border[3]).max(0.0), (h - border[0] - border[2]).max(0.0));
        let content_rect: Rect4 = (
            pad_rect.0 + padding[3],
            pad_rect.1 + padding[0],
            (pad_rect.2 - padding[1] - padding[3]).max(0.0),
            (pad_rect.3 - padding[0] - padding[2]).max(0.0),
        );
        let rect_of = |b: BgBox| match b {
            BgBox::Border | BgBox::Text => (0.0, 0.0, w, h),
            BgBox::Padding => pad_rect,
            BgBox::Content => content_rect,
        };
        let radii_of = |b: BgBox| match b {
            BgBox::Border | BgBox::Text => *radii,
            BgBox::Padding => shrink_radii(radii, border[0], border[1], border[2], border[3]),
            BgBox::Content => shrink_radii(radii, border[0] + padding[0], border[1] + padding[1], border[2] + padding[2], border[3] + padding[3]),
        };
        let text_mask: Option<Pixmap> = if any_text { self.text_mask(idx, ts, tw, th) } else { None };
        let mut group: Option<Pixmap> = if any_blend { Pixmap::new(tw, th) } else { None };
        let lctx = LenCtx { font_size: s.font_size, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
        {
            let dest: &mut Pixmap = match group.as_mut() {
                Some(g) => g,
                None => &mut *target,
            };
            // Clip mask for a layer's box (None = the caller's clip, i.e. the rounded border box).
            let mask_for = |b: BgBox| -> Option<Option<Mask>> {
                if b == BgBox::Border || b == BgBox::Text {
                    return Some(None);
                }
                let r = rect_of(b);
                if r.2 <= 0.0 || r.3 <= 0.0 {
                    return None;
                }
                let path = rrect_path(r.0, r.1, r.2, r.3, &radii_of(b))?;
                Some(mask_from_path(clip, &path, ts, tw, th))
            };
            // Background color (bottom).
            if s.background_color.a > 0.0 {
                if color_ext.clip == BgBox::Text {
                    if let (Some(tm), Some(mut tmp)) = (&text_mask, Pixmap::new(tw, th)) {
                        if let Some(p) = rect_path(0.0, 0.0, w, h) {
                            tmp.fill_path(&p, &solid(s.background_color), FillRule::Winding, ts, None);
                        }
                        mul_alpha(&mut tmp, tm);
                        dest.draw_pixmap(0, 0, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), clip);
                    }
                } else if let Some(m) = mask_for(color_ext.clip) {
                    let r = rect_of(color_ext.clip);
                    if let Some(path) = rrect_path(r.0, r.1, r.2, r.3, &radii_of(color_ext.clip)) {
                        dest.fill_path(&path, &solid(s.background_color), FillRule::Winding, ts, m.as_ref().or(clip));
                    }
                }
            }
            for (i, image) in s.bg_images.iter().enumerate().rev() {
                let e = ext_at(i);
                let size = *s.bg_sizes.get(i % s.bg_sizes.len().max(1)).unwrap_or(&BgSize::Auto);
                let pos = *s.bg_positions.get(i % s.bg_positions.len().max(1)).unwrap_or(&(Len::Pct(0.0), Len::Pct(0.0)));
                let rep = *s.bg_repeats.get(i % s.bg_repeats.len().max(1)).unwrap_or(&(true, true));
                let origin = rect_of(e.origin);
                if e.clip == BgBox::Text {
                    let (Some(tm), Some(mut tmp)) = (&text_mask, Pixmap::new(tw, th)) else { continue };
                    self.draw_bg_layer(&mut tmp, image, size, pos, rep, &e, origin, w, h, ts, None, BlendMode::SourceOver, &lctx);
                    mul_alpha(&mut tmp, tm);
                    let pp = PixmapPaint { blend_mode: e.blend, ..PixmapPaint::default() };
                    dest.draw_pixmap(0, 0, tmp.as_ref(), &pp, Transform::identity(), clip);
                } else if let Some(m) = mask_for(e.clip) {
                    self.draw_bg_layer(dest, image, size, pos, rep, &e, origin, w, h, ts, m.as_ref().or(clip), e.blend, &lctx);
                }
            }
        }
        if let Some(g) = group {
            target.draw_pixmap(0, 0, g.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bg_layer(&mut self, dest: &mut Pixmap, image: &BgImage, size: BgSize, pos: (Len, Len), rep: (bool, bool), e: &BgExt, origin: Rect4, w: f32, h: f32, ts: Transform, mask: Option<&Mask>, blend: BlendMode, _lctx: &LenCtx) {
        let (_, _, aw, ah) = origin;
        enum Fill {
            Shader(Shader<'static>),
            Pix(Box<Pixmap>),
        }
        let (tw0, th0, decoded) = match image {
            BgImage::Gradient(_) => match size {
                BgSize::Explicit(a, b) => (a.resolve(aw).unwrap_or(aw), b.resolve(ah).unwrap_or(ah), None),
                _ => (aw, ah, None),
            },
            BgImage::Url(url) => {
                let Some(d) = self.load_image(url) else { return };
                let (iw, ih) = (d.w as f32, d.h as f32);
                let (a, b) = match size {
                    BgSize::Auto => (iw, ih),
                    BgSize::Cover => {
                        let k = (aw / iw).max(ah / ih);
                        (iw * k, ih * k)
                    }
                    BgSize::Contain => {
                        let k = (aw / iw).min(ah / ih);
                        (iw * k, ih * k)
                    }
                    BgSize::Explicit(a, b) => match (a.resolve(aw), b.resolve(ah)) {
                        (Some(x), Some(y)) => (x, y),
                        (Some(x), None) => (x, x * ih / iw),
                        (None, Some(y)) => (y * iw / ih, y),
                        (None, None) => (iw, ih),
                    },
                };
                (a, b, Some(d))
            }
        };
        if tw0 <= 0.0 || th0 <= 0.0 || aw <= 0.0 || ah <= 0.0 {
            return;
        }
        let (tw_, th_, tiles) = layout_tiles(origin, tw0, th0, pos, e.off, rep, e.rep, w, h);
        let fill = match image {
            BgImage::Gradient(g @ Gradient::Conic { .. }) => match gradient::conic_pixmap(g, tw_, th_, self.scale) {
                Some(p) => Fill::Pix(Box::new(p)),
                None => return,
            },
            BgImage::Gradient(g) => match gradient::build_shader(g, tw_, th_, _lctx) {
                Some(sh) => Fill::Shader(sh),
                None => return,
            },
            BgImage::Url(_) => {
                let d = decoded.unwrap();
                let dev = (tw_ * self.scale).ceil().max(1.0) as u32;
                let dev_h = (th_ * self.scale).ceil().max(1.0) as u32;
                match d.to_pixmap(Some((dev, dev_h))) {
                    Some(p) => Fill::Pix(Box::new(p)),
                    None => return,
                }
            }
        };
        for (tx, ty) in tiles {
            let shader = match &fill {
                Fill::Shader(sh) => {
                    let mut sh = sh.clone();
                    sh.transform(Transform::from_translate(tx, ty));
                    sh
                }
                Fill::Pix(pm) => {
                    let t = Transform::from_translate(tx, ty).pre_scale(tw_ / pm.width() as f32, th_ / pm.height() as f32);
                    Pattern::new(Pixmap::as_ref(pm), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, t)
                }
            };
            let paint = Paint { shader, anti_alias: true, blend_mode: blend, ..Paint::default() };
            let (x0, y0) = (tx.max(0.0), ty.max(0.0));
            let (x1, y1) = ((tx + tw_).min(w), (ty + th_).min(h));
            if let Some(p) = rect_path(x0, y0, x1 - x0, y1 - y0) {
                dest.fill_path(&p, &paint, FillRule::Winding, ts, mask);
            }
        }
    }

    /// Alpha mask of all text in the subtree of `idx` (rendered in opaque black).
    fn text_mask(&mut self, idx: usize, ts: Transform, tw: u32, th: u32) -> Option<Pixmap> {
        let mut pm = Pixmap::new(tw, th)?;
        self.text_into(idx, &mut pm, ts);
        Some(pm)
    }

    fn text_into(&mut self, idx: usize, pm: &mut Pixmap, ts: Transform) {
        let (w, h, border, pad, children, visible) = {
            let b = &self.tree.boxes[idx];
            (b.w, b.h, b.border, b.padding, b.children.clone(), b.style.visible)
        };
        if visible {
            let cx = border[3] + pad[3];
            let cy = border[0] + pad[0];
            let cwid = (w - border[1] - border[3] - pad[1] - pad[3]).max(0.0);
            let scale = self.scale;
            if let BoxKind::Text(block) = &mut self.tree.boxes[idx].kind {
                let saved: Vec<_> = block.runs.iter().map(|r| r.style.clone()).collect();
                for r in block.runs.iter_mut() {
                    r.style.color = Rgba::BLACK;
                    r.style.bg = None;
                    r.style.shadows = std::rc::Rc::new(vec![]);
                }
                crate::paint::paint_text(block, self.eng, pm, ts.pre_translate(cx, cy), None, cwid, scale, None);
                for (r, st) in block.runs.iter_mut().zip(saved) {
                    r.style = st;
                }
            }
        }
        let _ = h;
        for c in children {
            let (cs, cx, cy, cw, ch) = {
                let b = &self.tree.boxes[c];
                (b.style.clone(), b.x, b.y, b.w, b.h)
            };
            let cts = self.css_transform(&cs, cw, ch, ts.pre_translate(cx, cy));
            if cts.is_finite() {
                self.text_into(c, pm, cts);
            }
        }
    }
}
