//! 3D transforms: individual `translate` / `rotate` / `scale`, 3D transform functions, `perspective`,
//! `perspective-origin`, `transform-style: preserve-3d` (best effort), `backface-visibility`, `transform-box`.
//!
//! tiny-skia only has affine transforms. An element whose resulting transform is not affine (or that must be
//! back-face culled) is rendered flat into a layer and warped with a projective (homography) resampler.

use crate::css::{parse_angle, parse_number, parse_len, split_function, split_top, Len, LenCtx};
use crate::paint::Painter;
use crate::style::{Style, Tf};
use tiny_skia::{Mask, Pixmap, PixmapPaint, Transform};

pub type M4 = [[f32; 4]; 4];

pub const ID: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [[0.0; 4]; 4];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

fn translate(x: f32, y: f32, z: f32) -> M4 {
    let mut m = ID;
    m[0][3] = x;
    m[1][3] = y;
    m[2][3] = z;
    m
}

fn scale(x: f32, y: f32, z: f32) -> M4 {
    let mut m = ID;
    m[0][0] = x;
    m[1][1] = y;
    m[2][2] = z;
    m
}

fn rotate(x: f32, y: f32, z: f32, a: f32) -> M4 {
    let l = (x * x + y * y + z * z).sqrt();
    if l == 0.0 {
        return ID;
    }
    let (x, y, z) = (x / l, y / l, z / l);
    let (s, c) = a.sin_cos();
    let t = 1.0 - c;
    [
        [c + x * x * t, x * y * t - z * s, x * z * t + y * s, 0.0],
        [y * x * t + z * s, c + y * y * t, y * z * t - x * s, 0.0],
        [z * x * t - y * s, z * y * t + x * s, c + z * z * t, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn perspective_m(d: f32) -> M4 {
    let mut m = ID;
    if d > 0.0 {
        m[3][2] = -1.0 / d;
    }
    m
}

/// One function of a `transform` list that needs the box size to resolve (translate) or is a plain matrix.
#[derive(Clone, Debug)]
pub enum Op {
    Translate(Len, Len, f32),
    M(M4),
}

#[derive(Clone, Debug)]
pub struct T3 {
    pub translate: Option<(Len, Len, f32)>,
    pub rotate: Option<(f32, f32, f32, f32)>,
    pub scale: Option<[f32; 3]>,
    /// `transform` list, set only when it contains 3D parts (plain 2D lists stay in `Style::transform`).
    pub list: Option<Vec<Op>>,
    pub origin_z: f32,
    pub perspective: Option<f32>,
    pub persp_origin: (Len, Len),
    pub preserve3d: bool,
    pub backface_hidden: bool,
    pub content_box: bool,
}

impl Default for T3 {
    fn default() -> Self {
        T3 {
            translate: None,
            rotate: None,
            scale: None,
            list: None,
            origin_z: 0.0,
            perspective: None,
            persp_origin: (Len::Pct(50.0), Len::Pct(50.0)),
            preserve3d: false,
            backface_hidden: false,
            content_box: false,
        }
    }
}

impl T3 {
    pub fn has_ops(&self) -> bool {
        self.translate.is_some() || self.rotate.is_some() || self.scale.is_some() || self.list.is_some()
    }
    pub fn active(&self) -> bool {
        self.has_ops() || self.preserve3d || self.backface_hidden
    }
}

fn parse_ops(value: &str, lctx: &LenCtx) -> Option<(Vec<Op>, bool)> {
    let mut out = vec![];
    let mut is3d = false;
    for f in split_top(value, ' ') {
        let (name, args) = split_function(f)?;
        let a: Vec<&str> = split_top(args, ',');
        let num = |i: usize| a.get(i).and_then(|s| parse_number(s));
        let len = |i: usize| a.get(i).and_then(|s| parse_len(s, lctx));
        let ang = |i: usize| a.get(i).and_then(|s| parse_angle(s));
        let px = |i: usize| len(i).and_then(|l| if let Len::Px(p) = l { Some(p) } else { None });
        match name.as_str() {
            "translate" => out.push(Op::Translate(len(0)?, len(1).unwrap_or(Len::Px(0.0)), 0.0)),
            "translatex" => out.push(Op::Translate(len(0)?, Len::Px(0.0), 0.0)),
            "translatey" => out.push(Op::Translate(Len::Px(0.0), len(0)?, 0.0)),
            "translatez" => {
                is3d = true;
                out.push(Op::M(translate(0.0, 0.0, px(0)?)))
            }
            "translate3d" => {
                is3d = true;
                out.push(Op::Translate(len(0)?, len(1)?, px(2)?))
            }
            "scale" => out.push(Op::M(scale(num(0)?, num(1).or(num(0))?, 1.0))),
            "scalex" => out.push(Op::M(scale(num(0)?, 1.0, 1.0))),
            "scaley" => out.push(Op::M(scale(1.0, num(0)?, 1.0))),
            "scalez" => {
                is3d = true;
                out.push(Op::M(scale(1.0, 1.0, num(0)?)))
            }
            "scale3d" => {
                is3d = true;
                out.push(Op::M(scale(num(0)?, num(1)?, num(2)?)))
            }
            "rotate" | "rotatez" => out.push(Op::M(rotate(0.0, 0.0, 1.0, ang(0)?))),
            "rotatex" => {
                is3d = true;
                out.push(Op::M(rotate(1.0, 0.0, 0.0, ang(0)?)))
            }
            "rotatey" => {
                is3d = true;
                out.push(Op::M(rotate(0.0, 1.0, 0.0, ang(0)?)))
            }
            "rotate3d" => {
                is3d = true;
                out.push(Op::M(rotate(num(0)?, num(1)?, num(2)?, ang(3)?)))
            }
            "skew" | "skewx" | "skewy" => {
                let (ax, ay) = match name.as_str() {
                    "skew" => (ang(0)?, ang(1).unwrap_or(0.0)),
                    "skewx" => (ang(0)?, 0.0),
                    _ => (0.0, ang(0)?),
                };
                let mut m = ID;
                m[0][1] = ax.tan();
                m[1][0] = ay.tan();
                out.push(Op::M(m));
            }
            "perspective" => {
                is3d = true;
                let d = if a.first().map(|s| s.trim()) == Some("none") { 0.0 } else { px(0)? };
                out.push(Op::M(perspective_m(d)));
            }
            "matrix" if a.len() == 6 => {
                let mut v = [0.0; 6];
                for (i, s) in v.iter_mut().enumerate() {
                    *s = num(i)?;
                }
                let mut m = ID;
                m[0][0] = v[0];
                m[1][0] = v[1];
                m[0][1] = v[2];
                m[1][1] = v[3];
                m[0][3] = v[4];
                m[1][3] = v[5];
                out.push(Op::M(m));
            }
            "matrix3d" if a.len() == 16 => {
                is3d = true;
                let mut m = ID;
                for i in 0..16 {
                    m[i % 4][i / 4] = num(i)?;
                }
                out.push(Op::M(m));
            }
            _ => return None,
        }
    }
    Some((out, is3d))
}

/// Property hook (called before the regular property switch). Returns true when fully handled.
pub fn apply(s: &mut Style, name: &str, v: &str, lctx: &LenCtx) -> bool {
    let lv = v.to_ascii_lowercase();
    match name {
        "transform" => {
            if lv.trim() == "none" {
                if let Some(e) = s.ext.as_mut() {
                    std::rc::Rc::make_mut(e).t3.list = None;
                }
                return false;
            }
            match parse_ops(v, lctx) {
                Some((ops, true)) => {
                    s.transform.clear();
                    crate::borders::ext(s).t3.list = Some(ops);
                    true
                }
                Some((_, false)) => {
                    if let Some(e) = s.ext.as_mut() {
                        std::rc::Rc::make_mut(e).t3.list = None;
                    }
                    false
                }
                None => true, // invalid: ignore declaration entirely
            }
        }
        "translate" => {
            let t = split_top(v, ' ');
            let e = &mut crate::borders::ext(s).t3;
            if lv.trim() == "none" {
                e.translate = None;
            } else if let Some(x) = t.first().and_then(|x| parse_len(x, lctx)) {
                let y = t.get(1).and_then(|x| parse_len(x, lctx)).unwrap_or(Len::Px(0.0));
                let z = t.get(2).and_then(|x| parse_len(x, lctx)).and_then(|l| if let Len::Px(p) = l { Some(p) } else { None }).unwrap_or(0.0);
                e.translate = Some((x, y, z));
            }
            true
        }
        "scale" => {
            let t: Vec<f32> = lv.split_whitespace().filter_map(|x| x.strip_suffix('%').and_then(parse_number).map(|n| n / 100.0).or_else(|| parse_number(x))).collect();
            let e = &mut crate::borders::ext(s).t3;
            match t.len() {
                _ if lv.trim() == "none" => e.scale = None,
                1 => e.scale = Some([t[0], t[0], 1.0]),
                2 => e.scale = Some([t[0], t[1], 1.0]),
                3 => e.scale = Some([t[0], t[1], t[2]]),
                _ => {}
            }
            true
        }
        "rotate" => {
            let toks: Vec<&str> = lv.split_whitespace().collect();
            let e = &mut crate::borders::ext(s).t3;
            let r = match toks.as_slice() {
                ["none"] => {
                    e.rotate = None;
                    return true;
                }
                [a] => parse_angle(a).map(|a| (0.0, 0.0, 1.0, a)),
                ["x", a] => parse_angle(a).map(|a| (1.0, 0.0, 0.0, a)),
                ["y", a] => parse_angle(a).map(|a| (0.0, 1.0, 0.0, a)),
                ["z", a] => parse_angle(a).map(|a| (0.0, 0.0, 1.0, a)),
                [x, y, z, a] => match (parse_number(x), parse_number(y), parse_number(z), parse_angle(a)) {
                    (Some(x), Some(y), Some(z), Some(a)) => Some((x, y, z, a)),
                    _ => None,
                },
                _ => None,
            };
            if r.is_some() {
                e.rotate = r;
            }
            true
        }
        "transform-origin" => {
            let toks = split_top(v, ' ');
            if toks.len() == 3 {
                let z = parse_len(toks[2], lctx).and_then(|l| if let Len::Px(p) = l { Some(p) } else { None }).unwrap_or(0.0);
                if let Some(p) = crate::gradient::parse_position(&format!("{} {}", toks[0], toks[1]), lctx) {
                    s.transform_origin = p;
                    crate::borders::ext(s).t3.origin_z = z;
                }
                return true;
            }
            if let Some(e) = s.ext.as_mut() {
                std::rc::Rc::make_mut(e).t3.origin_z = 0.0;
            }
            false
        }
        "perspective" => {
            let e = &mut crate::borders::ext(s).t3;
            e.perspective = if lv.trim() == "none" { None } else { parse_len(v, lctx).and_then(|l| if let Len::Px(p) = l { Some(p) } else { None }).filter(|p| *p > 0.0) };
            true
        }
        "perspective-origin" => {
            if let Some(p) = crate::gradient::parse_position(v, lctx) {
                crate::borders::ext(s).t3.persp_origin = p;
            }
            true
        }
        "transform-style" => {
            crate::borders::ext(s).t3.preserve3d = lv.trim() == "preserve-3d";
            true
        }
        "backface-visibility" => {
            crate::borders::ext(s).t3.backface_hidden = lv.trim() == "hidden";
            true
        }
        "transform-box" => {
            crate::borders::ext(s).t3.content_box = matches!(lv.trim(), "content-box" | "fill-box");
            true
        }
        _ => false,
    }
}

/// The element's own transform (local border-box coordinates -> parent-local), including transform-origin.
pub fn local_matrix(s: &Style, w: f32, h: f32, border: [f32; 4], padding: [f32; 4]) -> Option<M4> {
    let t = &s.ext.as_ref()?.t3;
    if !t.has_ops() {
        return None;
    }
    let (bx, by, bw, bh) = if t.content_box {
        (border[3] + padding[3], border[0] + padding[0], (w - border[1] - border[3] - padding[1] - padding[3]).max(0.0), (h - border[0] - border[2] - padding[0] - padding[2]).max(0.0))
    } else {
        (0.0, 0.0, w, h)
    };
    let ox = bx + s.transform_origin.0.resolve(bw).unwrap_or(bw / 2.0);
    let oy = by + s.transform_origin.1.resolve(bh).unwrap_or(bh / 2.0);
    let mut m = translate(ox, oy, t.origin_z);
    if let Some((x, y, z)) = t.translate {
        m = mul(&m, &translate(x.resolve(w).unwrap_or(0.0), y.resolve(h).unwrap_or(0.0), z));
    }
    if let Some((x, y, z, a)) = t.rotate {
        m = mul(&m, &rotate(x, y, z, a));
    }
    if let Some(sc) = t.scale {
        m = mul(&m, &scale(sc[0], sc[1], sc[2]));
    }
    if let Some(list) = &t.list {
        for op in list {
            let o = match op {
                Op::Translate(x, y, z) => translate(x.resolve(w).unwrap_or(0.0), y.resolve(h).unwrap_or(0.0), *z),
                Op::M(m) => *m,
            };
            m = mul(&m, &o);
        }
    } else {
        for f in &s.transform {
            let o = match *f {
                Tf::Translate(x, y) => translate(x.resolve(w).unwrap_or(0.0), y.resolve(h).unwrap_or(0.0), 0.0),
                Tf::Scale(x, y) => scale(x, y, 1.0),
                Tf::Rotate(a) => rotate(0.0, 0.0, 1.0, a),
                Tf::Skew(a, b) => {
                    let mut k = ID;
                    k[0][1] = a.tan();
                    k[1][0] = b.tan();
                    k
                }
                Tf::Matrix(v) => {
                    let mut k = ID;
                    k[0][0] = v[0];
                    k[1][0] = v[1];
                    k[0][1] = v[2];
                    k[1][1] = v[3];
                    k[0][3] = v[4];
                    k[1][3] = v[5];
                    k
                }
            };
            m = mul(&m, &o);
        }
    }
    Some(mul(&m, &translate(-ox, -oy, -t.origin_z)))
}

/// Perspective matrix a parent applies to its children, in the parent's local coordinates.
pub fn parent_perspective(s: &Style, w: f32, h: f32) -> Option<M4> {
    let t = &s.ext.as_ref()?.t3;
    let d = t.perspective?;
    let px = t.persp_origin.0.resolve(w).unwrap_or(w / 2.0);
    let py = t.persp_origin.1.resolve(h).unwrap_or(h / 2.0);
    Some(mul(&mul(&translate(px, py, 0.0), &perspective_m(d)), &translate(-px, -py, 0.0)))
}

fn from_affine(t: Transform) -> M4 {
    let mut m = ID;
    m[0][0] = t.sx;
    m[0][1] = t.kx;
    m[0][3] = t.tx;
    m[1][0] = t.ky;
    m[1][1] = t.sy;
    m[1][3] = t.ty;
    m
}

/// Painter state for 3D (kept in one field of `Painter`).
#[derive(Default)]
pub struct State {
    /// Perspective the parent applies to the element being painted.
    pub persp: Option<M4>,
    /// Accumulated local->device matrix when the parent is `preserve-3d`.
    pub ctx: Option<M4>,
    /// Full matrix of the element currently being painted (read by `paint_content` for its children).
    pub cur_full: Option<M4>,
    pub skip_children: bool,
}

/// Reduces a 4x4 to the 3x3 acting on the z=0 plane.
fn plane(m: &M4) -> [[f32; 3]; 3] {
    let r = [0usize, 1, 3];
    let mut o = [[0.0; 3]; 3];
    for (i, &ri) in r.iter().enumerate() {
        for (j, &cj) in r.iter().enumerate() {
            o[i][j] = m[ri][cj];
        }
    }
    o
}

fn inv3(m: &[[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let c = |r: usize, c: usize| m[r][c] as f64;
    let det = c(0, 0) * (c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1)) - c(0, 1) * (c(1, 0) * c(2, 2) - c(1, 2) * c(2, 0)) + c(0, 2) * (c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0));
    if det.abs() < 1e-12 {
        return None;
    }
    let d = 1.0 / det;
    let mut o = [[0.0f32; 3]; 3];
    o[0][0] = ((c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1)) * d) as f32;
    o[0][1] = ((c(0, 2) * c(2, 1) - c(0, 1) * c(2, 2)) * d) as f32;
    o[0][2] = ((c(0, 1) * c(1, 2) - c(0, 2) * c(1, 1)) * d) as f32;
    o[1][0] = ((c(1, 2) * c(2, 0) - c(1, 0) * c(2, 2)) * d) as f32;
    o[1][1] = ((c(0, 0) * c(2, 2) - c(0, 2) * c(2, 0)) * d) as f32;
    o[1][2] = ((c(0, 2) * c(1, 0) - c(0, 0) * c(1, 2)) * d) as f32;
    o[2][0] = ((c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0)) * d) as f32;
    o[2][1] = ((c(0, 1) * c(2, 0) - c(0, 0) * c(2, 1)) * d) as f32;
    o[2][2] = ((c(0, 0) * c(1, 1) - c(0, 1) * c(1, 0)) * d) as f32;
    Some(o)
}

fn project(h: &[[f32; 3]; 3], x: f32, y: f32) -> (f32, f32, f32) {
    (h[0][0] * x + h[0][1] * y + h[0][2], h[1][0] * x + h[1][1] * y + h[1][2], h[2][0] * x + h[2][1] * y + h[2][2])
}

/// Warps `src` (premultiplied) through `a` (src pixel -> device) into a new pixmap covering the visible device region.
fn warp(src: &Pixmap, a: &[[f32; 3]; 3], cw: u32, ch: u32) -> Option<(i32, i32, Pixmap)> {
    let inv = inv3(a)?;
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let corners = [(0.0, 0.0), (sw, 0.0), (sw, sh), (0.0, sh)];
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, cw as f32, ch as f32);
    let proj: Vec<(f32, f32, f32)> = corners.iter().map(|&(x, y)| project(a, x, y)).collect();
    if proj.iter().all(|p| p.2 > 1e-4) {
        let xs: Vec<f32> = proj.iter().map(|p| p.0 / p.2).collect();
        let ys: Vec<f32> = proj.iter().map(|p| p.1 / p.2).collect();
        x0 = x0.max(xs.iter().cloned().fold(f32::MAX, f32::min).floor() - 1.0);
        y0 = y0.max(ys.iter().cloned().fold(f32::MAX, f32::min).floor() - 1.0);
        x1 = x1.min(xs.iter().cloned().fold(f32::MIN, f32::max).ceil() + 1.0);
        y1 = y1.min(ys.iter().cloned().fold(f32::MIN, f32::max).ceil() + 1.0);
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (ox, oy) = (x0 as i32, y0 as i32);
    let (ow, oh) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let mut out = Pixmap::new(ow.max(1), oh.max(1))?;
    let sd = src.data();
    let (iw, ih) = (src.width() as i32, src.height() as i32);
    let fetch = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= iw || y >= ih {
            return [0.0; 4];
        }
        let i = ((y * iw + x) * 4) as usize;
        [sd[i] as f32, sd[i + 1] as f32, sd[i + 2] as f32, sd[i + 3] as f32]
    };
    let od = out.data_mut();
    for py in 0..oh as i32 {
        for px in 0..ow as i32 {
            let dx = (px + ox) as f32 + 0.5;
            let dy = (py + oy) as f32 + 0.5;
            let (sx, sy, sz) = project(&inv, dx, dy);
            if sz.abs() < 1e-9 {
                continue;
            }
            let (u, v) = (sx / sz, sy / sz);
            // Reject points behind the camera (the inverse maps them to mirrored positions).
            if a[2][0] * u + a[2][1] * v + a[2][2] <= 0.0 {
                continue;
            }
            if u < 0.0 || v < 0.0 || u > sw || v > sh {
                continue;
            }
            let (fu, fv) = (u - 0.5, v - 0.5);
            let (iu, iv) = (fu.floor(), fv.floor());
            let (tx, ty) = (fu - iu, fv - iv);
            let (iu, iv) = (iu as i32, iv as i32);
            let (p00, p10, p01, p11) = (fetch(iu, iv), fetch(iu + 1, iv), fetch(iu, iv + 1), fetch(iu + 1, iv + 1));
            let o = ((py * ow as i32 + px) * 4) as usize;
            for k in 0..4 {
                let top = p00[k] + (p10[k] - p00[k]) * tx;
                let bot = p01[k] + (p11[k] - p01[k]) * tx;
                od[o + k] = (top + (bot - top) * ty + 0.5) as u8;
            }
            // keep premultiplied invariant
            let al = od[o + 3];
            for k in 0..3 {
                if od[o + k] > al {
                    od[o + k] = al;
                }
            }
        }
    }
    Some((ox, oy, out))
}

pub(crate) enum Outcome {
    /// Paint normally with this affine transform.
    Affine(Transform),
    /// Fully handled (warped or culled).
    Done,
}

impl Painter<'_> {
    /// Entry point from `paint_box` when the element has ops or sits inside a preserve-3d context.
    pub(crate) fn paint_box_3d(&mut self, idx: usize, target: &mut Pixmap, parent_ts: Transform, clip: Option<&Mask>, is_root: bool) -> Outcome {
        let (style, bx, by, bw, bh, border, padding) = {
            let b = &self.tree.boxes[idx];
            (b.style.clone(), b.x, b.y, b.w, b.h, b.border, b.padding)
        };
        let parent_full = self.x3.ctx.unwrap_or_else(|| from_affine(parent_ts));
        let mut full = parent_full;
        if !is_root {
            if let Some(p) = self.x3.persp {
                full = mul(&full, &p);
            }
            full = mul(&full, &translate(bx, by, 0.0));
        }
        if let Some(m) = local_matrix(&style, bw, bh, border, padding) {
            full = mul(&full, &m);
        }
        let hm = plane(&full);
        let (cw, ch) = (self.cw, self.ch);
        // orientation of the projected border box (negative = back face)
        let ps: Vec<(f32, f32, f32)> = [(0.0, 0.0), (bw, 0.0), (bw, bh)].iter().map(|&(x, y)| project(&hm, x, y)).collect();
        let behind = ps.iter().any(|p| p.2 <= 1e-6);
        let back = if behind {
            false
        } else {
            let q: Vec<(f32, f32)> = ps.iter().map(|p| (p.0 / p.2, p.1 / p.2)).collect();
            (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[1].1 - q[0].1) * (q[2].0 - q[0].0) < 0.0
        };
        let t3 = style.ext.as_ref().map(|e| e.t3.clone()).unwrap_or_default();
        if back && t3.backface_hidden {
            return Outcome::Done;
        }
        let affine = hm[2][0].abs() < 1e-7 && hm[2][1].abs() < 1e-7 && (hm[2][2] - 1.0).abs() < 1e-6;
        if affine && !t3.preserve3d {
            let ts = Transform::from_row(hm[0][0], hm[1][0], hm[0][1], hm[1][1], hm[0][2], hm[1][2]);
            self.x3.cur_full = None;
            return Outcome::Affine(ts);
        }
        if affine {
            // preserve-3d container with an affine matrix: paint itself normally, children get the 4x4 context
            let ts = Transform::from_row(hm[0][0], hm[1][0], hm[0][1], hm[1][1], hm[0][2], hm[1][2]);
            self.x3.cur_full = Some(full);
            return Outcome::Affine(ts);
        }
        if behind && ps.iter().all(|p| p.2 <= 1e-6) {
            return Outcome::Done;
        }
        // Flatten: render the element's own content into a layer, then warp.
        let scale_f = self.scale;
        let preserve = t3.preserve3d;
        let (x0, y0, x1, y1) = match self.subtree_bounds(idx, true) {
            Some(b) if !preserve => (b[0], b[1], b[2], b[3]),
            _ => (0.0, 0.0, bw, bh),
        };
        let pad = 2.0f32;
        let lw = ((x1 - x0) * scale_f + pad * 2.0).ceil();
        let lh = ((y1 - y0) * scale_f + pad * 2.0).ceil();
        if lw < 1.0 || lh < 1.0 || lw > 6000.0 || lh > 6000.0 {
            return Outcome::Done;
        }
        let Some(mut layer) = Pixmap::new(lw as u32, lh as u32) else { return Outcome::Done };
        let lts = Transform::from_scale(scale_f, scale_f).post_translate(pad - x0 * scale_f, pad - y0 * scale_f);
        let saved = (self.x3.persp.take(), self.x3.ctx.take(), self.x3.cur_full.take());
        self.x3.skip_children = preserve;
        self.paint_content(idx, &mut layer, lts, None, Some((0, 0)));
        self.x3.skip_children = false;
        self.x3.persp = saved.0;
        self.x3.ctx = saved.1;
        self.x3.cur_full = saved.2;
        // layer pixel -> local css px -> device
        let l2d = {
            let m = [[1.0 / scale_f, 0.0, x0 - pad / scale_f], [0.0, 1.0 / scale_f, y0 - pad / scale_f], [0.0, 0.0, 1.0]];
            let mut o = [[0.0f32; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    o[i][j] = (0..3).map(|k| hm[i][k] * m[k][j]).sum();
                }
            }
            o
        };
        if let Some((ox, oy, wp)) = warp(&layer, &l2d, cw, ch) {
            let pp = PixmapPaint { opacity: style.opacity.clamp(0.0, 1.0), ..PixmapPaint::default() };
            target.draw_pixmap(ox, oy, wp.as_ref(), &pp, Transform::identity(), clip);
        }
        if preserve {
            self.paint_children_3d(idx, target, full, clip);
        }
        Outcome::Done
    }

    /// Children of a preserve-3d element, drawn back to front by transformed depth.
    pub(crate) fn paint_children_3d(&mut self, idx: usize, target: &mut Pixmap, full: M4, clip: Option<&Mask>) {
        let (kids, w, h) = {
            let b = &self.tree.boxes[idx];
            (b.children.clone(), b.w, b.h)
        };
        let persp = parent_perspective(&self.tree.boxes[idx].style, w, h);
        let mut order: Vec<(f32, usize)> = kids
            .iter()
            .map(|&c| {
                let b = &self.tree.boxes[c];
                let mut m = full;
                if let Some(p) = persp {
                    m = mul(&m, &p);
                }
                m = mul(&m, &translate(b.x, b.y, 0.0));
                if let Some(l) = local_matrix(&b.style, b.w, b.h, b.border, b.padding) {
                    m = mul(&m, &l);
                }
                let (cx, cy) = (b.w / 2.0, b.h / 2.0);
                let z = m[2][0] * cx + m[2][1] * cy + m[2][3];
                (z, c)
            })
            .collect();
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let saved = (self.x3.persp.take(), self.x3.ctx.take());
        self.x3.persp = persp;
        self.x3.ctx = Some(full);
        for (_, c) in order {
            self.paint_box(c, target, Transform::identity(), clip, false);
        }
        self.x3.persp = saved.0;
        self.x3.ctx = saved.1;
    }
}
