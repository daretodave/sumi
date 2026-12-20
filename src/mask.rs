//! CSS masking: `mask` / `mask-image` / `-webkit-mask*` with gradient and image layers.
//!
//! Every layer is rendered into a coverage plane (alpha, or luminance for `mask-mode: luminance`), the planes are
//! combined with `mask-composite` from the bottom layer up, and the result multiplies the element's rendered layer.
//! The painting area and positioning area are the border box (the initial values of `mask-clip` / `mask-origin`).

use crate::css::{Len, LenCtx, Rgba, parse_len, split_function, split_top};
use crate::gradient::{self, Gradient};
use crate::img::Decoded;
use std::rc::Rc;
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, Rect, SpreadMode, Transform};

#[derive(Clone, Debug)]
pub enum Src {
    None,
    Gradient(Gradient),
    Url(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MSize {
    Auto,
    Cover,
    Contain,
    Explicit(Len, Len),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    MatchSource,
    Alpha,
    Luminance,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comp {
    Add,
    Subtract,
    Intersect,
    Exclude,
}

#[derive(Clone, Debug, Default)]
pub struct MaskSpec {
    pub images: Vec<Src>,
    pub sizes: Vec<MSize>,
    pub positions: Vec<(Len, Len)>,
    pub repeats: Vec<(bool, bool)>,
    pub modes: Vec<Mode>,
    pub comps: Vec<Comp>,
}

impl MaskSpec {
    pub fn is_empty(&self) -> bool {
        self.images.iter().all(|i| matches!(i, Src::None))
    }
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

fn parse_src(t: &str, ctx: &LenCtx) -> Option<Src> {
    let t = t.trim();
    if t.eq_ignore_ascii_case("none") {
        return Some(Src::None);
    }
    let (name, args) = split_function(t)?;
    if name == "url" {
        return Some(Src::Url(args.trim().trim_matches(|c| c == '"' || c == '\'').to_string()));
    }
    if gradient::is_gradient_fn(&name) {
        return gradient::parse_gradient(t, ctx, Rgba::BLACK).map(Src::Gradient);
    }
    None
}

fn parse_repeat(s: &str) -> Option<(bool, bool)> {
    let t: Vec<String> = s.split_whitespace().map(|x| x.to_ascii_lowercase()).collect();
    let one = |x: &str| -> Option<(bool, bool)> {
        Some(match x {
            "repeat" | "space" | "round" => (true, true),
            "no-repeat" => (false, false),
            "repeat-x" => (true, false),
            "repeat-y" => (false, true),
            _ => return None,
        })
    };
    match t.len() {
        1 => one(&t[0]),
        2 => {
            let on = |x: &str| match x {
                "repeat" | "space" | "round" => Some(true),
                "no-repeat" => Some(false),
                _ => None,
            };
            Some((on(&t[0])?, on(&t[1])?))
        }
        _ => None,
    }
}

fn parse_size(s: &str, ctx: &LenCtx) -> Option<MSize> {
    let t: Vec<String> = s.split_whitespace().map(|x| x.to_ascii_lowercase()).collect();
    match t.len() {
        1 => match t[0].as_str() {
            "cover" => Some(MSize::Cover),
            "contain" => Some(MSize::Contain),
            "auto" => Some(MSize::Auto),
            x => parse_len(x, ctx).map(|l| MSize::Explicit(l, Len::Auto)),
        },
        2 => Some(MSize::Explicit(parse_len(&t[0], ctx)?, parse_len(&t[1], ctx)?)),
        _ => None,
    }
}

fn parse_mode(t: &str) -> Option<Mode> {
    match t {
        "alpha" => Some(Mode::Alpha),
        "luminance" => Some(Mode::Luminance),
        "match-source" => Some(Mode::MatchSource),
        _ => None,
    }
}

fn parse_comp(t: &str) -> Option<Comp> {
    match t {
        "add" | "source-over" => Some(Comp::Add),
        "subtract" | "source-out" => Some(Comp::Subtract),
        "intersect" | "source-in" => Some(Comp::Intersect),
        "exclude" | "xor" => Some(Comp::Exclude),
        _ => None,
    }
}

fn list<T>(value: &str, f: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    split_top(value, ',').iter().map(|p| f(&p.to_ascii_lowercase())).collect()
}

/// `n` is the property name without a `-webkit-` prefix.
pub fn apply_prop(m: &mut MaskSpec, n: &str, value: &str, ctx: &LenCtx, _webkit: bool) {
    let v = value.trim();
    match n {
        "mask-image" | "mask-source" => {
            if let Some(v) = split_top(v, ',').iter().map(|p| parse_src(p, ctx)).collect::<Option<Vec<_>>>() {
                m.images = v;
            }
        }
        "mask-size" => {
            if let Some(v) = split_top(v, ',').iter().map(|p| parse_size(p, ctx)).collect::<Option<Vec<_>>>() {
                m.sizes = v;
            }
        }
        "mask-position" => {
            if let Some(v) = split_top(v, ',').iter().map(|p| gradient::parse_position(p, ctx)).collect::<Option<Vec<_>>>() {
                m.positions = v;
            }
        }
        "mask-repeat" => {
            if let Some(v) = split_top(v, ',').iter().map(|p| parse_repeat(p)).collect::<Option<Vec<_>>>() {
                m.repeats = v;
            }
        }
        "mask-mode" => {
            if let Some(v) = list(v, parse_mode) {
                m.modes = v;
            }
        }
        "mask-composite" => {
            if let Some(v) = list(v, parse_comp) {
                m.comps = v;
            }
        }
        "mask" => parse_shorthand(m, v, ctx),
        _ => {}
    }
}

fn parse_shorthand(m: &mut MaskSpec, v: &str, ctx: &LenCtx) {
    let mut out = MaskSpec::default();
    // Make `/` a standalone token.
    let mut norm = String::with_capacity(v.len() + 4);
    let mut depth = 0;
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c == '/' && depth == 0 {
            norm.push_str(" / ");
        } else {
            norm.push(c);
        }
    }
    if norm.trim().eq_ignore_ascii_case("none") {
        *m = out;
        return;
    }
    for layer in split_top(&norm, ',') {
        let mut image = Src::None;
        let mut pos: Vec<String> = vec![];
        let mut size: Vec<String> = vec![];
        let mut repeat: Vec<String> = vec![];
        let mut mode = Mode::MatchSource;
        let mut comp = Comp::Add;
        let mut in_size = false;
        for t in split_top(layer, ' ') {
            let lt = t.to_ascii_lowercase();
            if lt == "/" {
                in_size = true;
            } else if matches!(lt.as_str(), "repeat" | "no-repeat" | "repeat-x" | "repeat-y" | "space" | "round") {
                repeat.push(lt);
            } else if let Some(md) = parse_mode(&lt) {
                mode = md;
            } else if let Some(c) = parse_comp(&lt) {
                comp = c;
            } else if matches!(lt.as_str(), "border-box" | "padding-box" | "content-box" | "fill-box" | "stroke-box" | "view-box" | "margin-box" | "no-clip" | "text") {
            } else if lt == "none" || lt.contains('(') && (lt.starts_with("url(") || gradient::is_gradient_fn(lt.split('(').next().unwrap_or(""))) {
                if let Some(s) = parse_src(t, ctx) {
                    image = s;
                }
            } else if in_size {
                size.push(lt);
            } else {
                pos.push(lt);
            }
        }
        out.images.push(image);
        out.positions.push(if pos.is_empty() { (Len::Pct(0.0), Len::Pct(0.0)) } else { gradient::parse_position(&pos.join(" "), ctx).unwrap_or((Len::Pct(0.0), Len::Pct(0.0))) });
        out.sizes.push(if size.is_empty() { MSize::Auto } else { parse_size(&size.join(" "), ctx).unwrap_or(MSize::Auto) });
        out.repeats.push(if repeat.is_empty() { (true, true) } else { parse_repeat(&repeat.join(" ")).unwrap_or((true, true)) });
        out.modes.push(mode);
        out.comps.push(comp);
    }
    *m = out;
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

fn tile_starts(pos: f32, size: f32, area: f32, repeat: bool) -> Vec<f32> {
    if !repeat || size <= 0.0 {
        return vec![pos];
    }
    let mut s = pos - (pos / size).ceil() * size;
    if s > 0.0 {
        s -= size;
    }
    let mut v = Vec::new();
    while s < area && v.len() < 4096 {
        v.push(s);
        s += size;
    }
    v
}

fn pick<T: Copy>(v: &[T], i: usize, d: T) -> T {
    if v.is_empty() { d } else { v[i % v.len()] }
}

/// Combined coverage (0..=255) for a layer of `lw` x `lh` device pixels. `ts` maps the element's border box
/// (origin 0,0 size `w` x `h`) into that layer. Returns None when there is no usable layer.
#[allow(clippy::too_many_arguments)]
pub fn coverage_plane(spec: &MaskSpec, w: f32, h: f32, ts: Transform, lw: u32, lh: u32, scale: f32, ctx: &LenCtx, load: &mut dyn FnMut(&str) -> Option<Rc<Decoded>>) -> Option<Vec<u8>> {
    let n = spec.images.len();
    let mut acc: Option<Vec<u8>> = None;
    for i in (0..n).rev() {
        let mut plane = vec![0u8; (lw * lh) as usize];
        if let Some(pm) = render_layer(spec, i, w, h, ts, lw, lh, scale, ctx, load) {
            let luminance = pick(&spec.modes, i, Mode::MatchSource) == Mode::Luminance;
            for (d, px) in plane.iter_mut().zip(pm.data().chunks_exact(4)) {
                *d = if luminance {
                    // Premultiplied components already include alpha.
                    ((px[0] as f32 * 0.2126 + px[1] as f32 * 0.7152 + px[2] as f32 * 0.0722) + 0.5).min(255.0) as u8
                } else {
                    px[3]
                };
            }
        }
        acc = Some(match acc {
            None => plane,
            Some(mut dst) => {
                let comp = pick(&spec.comps, i, Comp::Add);
                for (d, s) in dst.iter_mut().zip(plane.iter()) {
                    let (dv, sv) = (*d as u32, *s as u32);
                    *d = match comp {
                        Comp::Add => sv + dv - (sv * dv + 127) / 255,
                        Comp::Subtract => (sv * (255 - dv) + 127) / 255,
                        Comp::Intersect => (sv * dv + 127) / 255,
                        Comp::Exclude => (sv * (255 - dv) + dv * (255 - sv) + 127) / 255,
                    } as u8;
                }
                dst
            }
        });
    }
    acc
}

#[allow(clippy::too_many_arguments)]
fn render_layer(spec: &MaskSpec, i: usize, w: f32, h: f32, ts: Transform, lw: u32, lh: u32, scale: f32, ctx: &LenCtx, load: &mut dyn FnMut(&str) -> Option<Rc<Decoded>>) -> Option<Pixmap> {
    let src = &spec.images[i];
    if matches!(src, Src::None) || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let size = pick(&spec.sizes, i, MSize::Auto);
    let pos = pick(&spec.positions, i, (Len::Pct(0.0), Len::Pct(0.0)));
    let rep = pick(&spec.repeats, i, (true, true));
    let mut pm = Pixmap::new(lw, lh)?;
    let mut decoded: Option<Rc<Decoded>> = None;
    let (tw, th) = match src {
        Src::Gradient(_) => match size {
            MSize::Explicit(a, b) => (a.resolve(w).unwrap_or(w), b.resolve(h).unwrap_or(h)),
            _ => (w, h),
        },
        Src::Url(u) => {
            let d = load(u)?;
            let (iw, ih) = (d.w as f32, d.h as f32);
            decoded = Some(d);
            match size {
                MSize::Auto => (iw, ih),
                MSize::Cover => {
                    let k = (w / iw).max(h / ih);
                    (iw * k, ih * k)
                }
                MSize::Contain => {
                    let k = (w / iw).min(h / ih);
                    (iw * k, ih * k)
                }
                MSize::Explicit(a, b) => match (a.resolve(w), b.resolve(h)) {
                    (Some(x), Some(y)) => (x, y),
                    (Some(x), None) => (x, x * ih / iw),
                    (None, Some(y)) => (y * iw / ih, y),
                    (None, None) => (iw, ih),
                },
            }
        }
        Src::None => return None,
    };
    if tw <= 0.0 || th <= 0.0 || !tw.is_finite() || !th.is_finite() {
        return None;
    }
    let px = pos.0.resolve(w - tw).unwrap_or(0.0);
    let py = pos.1.resolve(h - th).unwrap_or(0.0);
    let xs = tile_starts(px, tw, w, rep.0);
    let ys = tile_starts(py, th, h, rep.1);
    if xs.len() * ys.len() > 20000 {
        return None;
    }
    let shader = match src {
        Src::Gradient(g) => Some(gradient::build_shader(g, tw, th, ctx)?),
        _ => None,
    };
    let img_pm = match &decoded {
        Some(d) => Some(decoded_pixmap(d, tw, th, scale)?),
        None => None,
    };
    for &ty in &ys {
        for &tx in &xs {
            let (x0, y0) = (tx.max(0.0), ty.max(0.0));
            let (x1, y1) = ((tx + tw).min(w), (ty + th).min(h));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let mut paint = Paint { anti_alias: true, ..Paint::default() };
            if let Some(sh) = &shader {
                let mut s = sh.clone();
                s.transform(Transform::from_translate(tx, ty));
                paint.shader = s;
            } else if let Some(ip) = &img_pm {
                let t = Transform::from_translate(tx, ty).pre_scale(tw / ip.width() as f32, th / ip.height() as f32);
                paint.shader = Pattern::new(ip.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, t);
            }
            let mut pb = PathBuilder::new();
            pb.push_rect(Rect::from_ltrb(x0, y0, x1, y1)?);
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &paint, FillRule::Winding, ts, None);
            }
        }
    }
    Some(pm)
}

fn decoded_pixmap(d: &Decoded, tw: f32, th: f32, scale: f32) -> Option<Pixmap> {
    d.to_pixmap(Some(((tw * scale).ceil().max(1.0) as u32, (th * scale).ceil().max(1.0) as u32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 100.0, vh: 100.0 }
    }

    #[test]
    fn shorthand_layers() {
        let mut m = MaskSpec::default();
        apply_prop(&mut m, "mask", "linear-gradient(#000, transparent) center / 50% 50% no-repeat exclude, none", &ctx(), false);
        assert_eq!(m.images.len(), 2);
        assert_eq!(m.repeats[0], (false, false));
        assert_eq!(m.comps[0], Comp::Exclude);
        assert!(!m.is_empty());
    }
}
