//! `clip-path` basic shapes (inset / circle / ellipse / polygon / path), reference boxes and legacy `clip: rect()`.

use crate::css::{Len, LenCtx, parse_len, split_function, split_top};
use crate::gradient::parse_position;
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

const KAPPA: f32 = 0.552_284_75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RefBox {
    Border,
    Padding,
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Radius {
    Len(Len),
    ClosestSide,
    FarthestSide,
}

#[derive(Clone, Debug)]
pub enum Shape {
    /// Edges (top, right, bottom, left) as insets, corner radii (TL, TR, BR, BL) as (horizontal, vertical).
    Inset([Len; 4], [(Len, Len); 4]),
    Circle(Radius, (Len, Len)),
    Ellipse(Radius, Radius, (Len, Len)),
    Polygon(bool, Vec<(Len, Len)>),
    Path(bool, Path),
    /// Legacy `clip: rect(t, r, b, l)`; `None` = auto (the border box edge).
    Rect([Option<f32>; 4]),
}

#[derive(Clone, Debug)]
pub struct ClipPath {
    pub shape: Shape,
    pub rb: RefBox,
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

/// `none` -> Ok(None); invalid -> Err(()).
pub fn parse_clip_path(value: &str, ctx: &LenCtx) -> Result<Option<ClipPath>, ()> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let mut rb = RefBox::Border;
    let mut shape = None;
    for t in split_top(v, ' ') {
        match t.to_ascii_lowercase().as_str() {
            "border-box" | "margin-box" | "fill-box" | "stroke-box" | "view-box" => rb = RefBox::Border,
            "padding-box" => rb = RefBox::Padding,
            "content-box" => rb = RefBox::Content,
            _ => shape = Some(parse_shape(t, ctx).ok_or(())?),
        }
    }
    Ok(shape.map(|shape| ClipPath { shape, rb }))
}

fn parse_shape(t: &str, ctx: &LenCtx) -> Option<Shape> {
    let (name, args) = split_function(t)?;
    match name.as_str() {
        "inset" => {
            let (edges_s, round_s) = match find_word(args, "round") {
                Some(i) => (&args[..i], Some(&args[i + 5..])),
                None => (args, None),
            };
            let toks: Vec<Len> = split_top(edges_s, ' ').iter().map(|x| parse_len(x, ctx)).collect::<Option<_>>()?;
            let e = match toks.len() {
                1 => [toks[0]; 4],
                2 => [toks[0], toks[1], toks[0], toks[1]],
                3 => [toks[0], toks[1], toks[2], toks[1]],
                4 => [toks[0], toks[1], toks[2], toks[3]],
                _ => return None,
            };
            let round = match round_s {
                Some(r) => parse_corner_radii(r, ctx)?,
                None => [(Len::Px(0.0), Len::Px(0.0)); 4],
            };
            Some(Shape::Inset(e, round))
        }
        "circle" | "ellipse" => {
            let (head, at) = match find_word(args, "at") {
                Some(i) => (&args[..i], Some(&args[i + 2..])),
                None => (args, None),
            };
            let center = match at {
                Some(a) => parse_position(a, ctx)?,
                None => (Len::Pct(50.0), Len::Pct(50.0)),
            };
            let rad = |s: &str| -> Option<Radius> {
                match s.to_ascii_lowercase().as_str() {
                    "closest-side" => Some(Radius::ClosestSide),
                    "farthest-side" => Some(Radius::FarthestSide),
                    o => parse_len(o, ctx).filter(|l| *l != Len::Auto).map(Radius::Len),
                }
            };
            let toks = split_top(head.trim(), ' ');
            if name == "circle" {
                let r = match toks.len() {
                    0 => Radius::ClosestSide,
                    1 => rad(toks[0])?,
                    _ => return None,
                };
                Some(Shape::Circle(r, center))
            } else {
                match toks.len() {
                    0 => Some(Shape::Ellipse(Radius::ClosestSide, Radius::ClosestSide, center)),
                    2 => Some(Shape::Ellipse(rad(toks[0])?, rad(toks[1])?, center)),
                    _ => None,
                }
            }
        }
        "polygon" => {
            let mut parts = split_top(args, ',');
            let mut evenodd = false;
            if let Some(f) = parts.first() {
                let fl = f.to_ascii_lowercase();
                if fl == "evenodd" || fl == "nonzero" {
                    evenodd = fl == "evenodd";
                    parts.remove(0);
                }
            }
            let mut pts = Vec::new();
            for p in parts {
                let c = split_top(p, ' ');
                if c.len() != 2 {
                    return None;
                }
                pts.push((parse_len(c[0], ctx).filter(|l| *l != Len::Auto)?, parse_len(c[1], ctx).filter(|l| *l != Len::Auto)?));
            }
            if pts.is_empty() {
                return None;
            }
            Some(Shape::Polygon(evenodd, pts))
        }
        "path" => {
            let mut parts = split_top(args, ',');
            let mut evenodd = false;
            if parts.len() == 2 {
                evenodd = parts[0].eq_ignore_ascii_case("evenodd");
                parts.remove(0);
            }
            let d = parts.first()?.trim().trim_matches(|c| c == '"' || c == '\'');
            Some(Shape::Path(evenodd, parse_svg_path(d)?))
        }
        _ => None,
    }
}

/// Finds ` word ` as a whole token at paren depth 0 and returns the byte index where `word` starts.
fn find_word(s: &str, word: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(word) {
        let i = from + i;
        let before_ok = i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace();
        let after_ok = i + word.len() >= lower.len() || lower.as_bytes()[i + word.len()].is_ascii_whitespace();
        if before_ok && after_ok {
            return Some(i);
        }
        from = i + word.len();
    }
    None
}

/// border-radius style `a b c d / e f g h` -> per corner (TL, TR, BR, BL).
fn parse_corner_radii(s: &str, ctx: &LenCtx) -> Option<[(Len, Len); 4]> {
    let (h, v) = match s.split_once('/') {
        Some((h, v)) => (h, Some(v)),
        None => (s, None),
    };
    let expand = |x: &str| -> Option<[Len; 4]> {
        let t: Vec<Len> = split_top(x, ' ').iter().map(|y| parse_len(y, ctx).filter(|l| *l != Len::Auto)).collect::<Option<_>>()?;
        Some(match t.len() {
            1 => [t[0]; 4],
            2 => [t[0], t[1], t[0], t[1]],
            3 => [t[0], t[1], t[2], t[1]],
            4 => [t[0], t[1], t[2], t[3]],
            _ => return None,
        })
    };
    let hh = expand(h)?;
    let vv = match v {
        Some(v) => expand(v)?,
        None => hh,
    };
    Some(std::array::from_fn(|i| (hh[i], vv[i])))
}

/// `rect(t, r, b, l)` or `rect(t r b l)` for the legacy `clip` property.
pub fn parse_legacy_clip(value: &str, ctx: &LenCtx) -> Result<Option<ClipPath>, ()> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    let (name, args) = split_function(v).ok_or(())?;
    if name != "rect" {
        return Err(());
    }
    let toks: Vec<&str> = if args.contains(',') { split_top(args, ',') } else { split_top(args, ' ') };
    if toks.len() != 4 {
        return Err(());
    }
    let mut e = [None; 4];
    for (i, t) in toks.iter().enumerate() {
        if !t.eq_ignore_ascii_case("auto") {
            e[i] = Some(crate::css::parse_px(t, ctx).ok_or(())?);
        }
    }
    Ok(Some(ClipPath { shape: Shape::Rect(e), rb: RefBox::Border }))
}

// ---------------------------------------------------------------------------------------------
// SVG path data
// ---------------------------------------------------------------------------------------------

fn parse_svg_path(d: &str) -> Option<Path> {
    let b: Vec<char> = d.chars().collect();
    let mut i = 0usize;
    let mut pb = PathBuilder::new();
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let (mut lcx, mut lcy) = (0.0f32, 0.0f32); // last control point
    let mut cmd = ' ';
    let mut prev = ' ';
    let mut started = false;

    fn skip(b: &[char], i: &mut usize) {
        while *i < b.len() && (b[*i].is_whitespace() || b[*i] == ',') {
            *i += 1;
        }
    }
    fn num(b: &[char], i: &mut usize) -> Option<f32> {
        skip(b, i);
        let st = *i;
        if *i < b.len() && (b[*i] == '-' || b[*i] == '+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() {
            let c = b[*i];
            if c.is_ascii_digit() {
                *i += 1;
            } else if c == '.' && !dot {
                dot = true;
                *i += 1;
            } else if (c == 'e' || c == 'E') && *i > st && *i + 1 < b.len() && (b[*i + 1].is_ascii_digit() || b[*i + 1] == '-' || b[*i + 1] == '+') {
                *i += 2;
            } else {
                break;
            }
        }
        b[st..*i].iter().collect::<String>().parse::<f32>().ok()
    }
    fn flag(b: &[char], i: &mut usize) -> Option<bool> {
        skip(b, i);
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            '0' => Some(false),
            '1' => Some(true),
            _ => None,
        }
    }

    loop {
        skip(&b, &mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
        } else if cmd == ' ' || cmd == 'z' || cmd == 'Z' {
            return None;
        } else if cmd == 'M' {
            cmd = 'L';
        } else if cmd == 'm' {
            cmd = 'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
        let mut cur_ctl = None;
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (x, y) = (num(&b, &mut i)? + ox, num(&b, &mut i)? + oy);
                pb.move_to(x, y);
                (cx, cy, sx, sy) = (x, y, x, y);
                started = true;
            }
            'L' | 'H' | 'V' => {
                if !started {
                    return None;
                }
                let (x, y) = match cmd.to_ascii_uppercase() {
                    'L' => (num(&b, &mut i)? + ox, num(&b, &mut i)? + oy),
                    'H' => (num(&b, &mut i)? + ox, cy),
                    _ => (cx, num(&b, &mut i)? + oy),
                };
                pb.line_to(x, y);
                (cx, cy) = (x, y);
            }
            'C' => {
                let v: Vec<f32> = (0..6).map(|_| num(&b, &mut i)).collect::<Option<_>>()?;
                let (x1, y1, x2, y2, x, y) = (v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy, v[4] + ox, v[5] + oy);
                pb.cubic_to(x1, y1, x2, y2, x, y);
                cur_ctl = Some((x2, y2));
                (cx, cy) = (x, y);
            }
            'S' => {
                let v: Vec<f32> = (0..4).map(|_| num(&b, &mut i)).collect::<Option<_>>()?;
                let (x1, y1) = if matches!(prev, 'C' | 'S') { (2.0 * cx - lcx, 2.0 * cy - lcy) } else { (cx, cy) };
                let (x2, y2, x, y) = (v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy);
                pb.cubic_to(x1, y1, x2, y2, x, y);
                cur_ctl = Some((x2, y2));
                (cx, cy) = (x, y);
            }
            'Q' => {
                let v: Vec<f32> = (0..4).map(|_| num(&b, &mut i)).collect::<Option<_>>()?;
                let (x1, y1, x, y) = (v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy);
                pb.quad_to(x1, y1, x, y);
                cur_ctl = Some((x1, y1));
                (cx, cy) = (x, y);
            }
            'T' => {
                let v: Vec<f32> = (0..2).map(|_| num(&b, &mut i)).collect::<Option<_>>()?;
                let (x1, y1) = if matches!(prev, 'Q' | 'T') { (2.0 * cx - lcx, 2.0 * cy - lcy) } else { (cx, cy) };
                let (x, y) = (v[0] + ox, v[1] + oy);
                pb.quad_to(x1, y1, x, y);
                cur_ctl = Some((x1, y1));
                (cx, cy) = (x, y);
            }
            'A' => {
                let (rx, ry, rot) = (num(&b, &mut i)?, num(&b, &mut i)?, num(&b, &mut i)?);
                let (large, sweep) = (flag(&b, &mut i)?, flag(&b, &mut i)?);
                let (x, y) = (num(&b, &mut i)? + ox, num(&b, &mut i)? + oy);
                arc_to(&mut pb, cx, cy, rx, ry, rot, large, sweep, x, y);
                (cx, cy) = (x, y);
            }
            'Z' => {
                pb.close();
                (cx, cy) = (sx, sy);
            }
            _ => return None,
        }
        if let Some((a, b2)) = cur_ctl {
            (lcx, lcy) = (a, b2);
        }
        prev = cmd.to_ascii_uppercase();
    }
    pb.finish()
}

/// SVG elliptical arc -> cubic segments (endpoint to center parameterization).
#[allow(clippy::too_many_arguments)]
fn arc_to(pb: &mut PathBuilder, x0: f32, y0: f32, rx: f32, ry: f32, rot_deg: f32, large: bool, sweep: bool, x: f32, y: f32) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if (x0 == x && y0 == y) || rx == 0.0 || ry == 0.0 {
        pb.line_to(x, y);
        return;
    }
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
    let (x1p, y1p) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * y1p / ry, -co * ry * x1p / rx);
    let (cx, cy) = (cp * cxp - sp * cyp + (x0 + x) / 2.0, sp * cxp + cp * cyp + (y0 + y) / 2.0);
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let th1 = ang(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dth = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
    if !sweep && dth > 0.0 {
        dth -= std::f32::consts::TAU;
    } else if sweep && dth < 0.0 {
        dth += std::f32::consts::TAU;
    }
    let n = (dth.abs() / (std::f32::consts::FRAC_PI_2)).ceil().max(1.0) as usize;
    let step = dth / n as f32;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let pt = |a: f32| -> (f32, f32, f32, f32) {
        let (ca, sa) = (a.cos(), a.sin());
        // point and derivative direction
        (cx + cp * rx * ca - sp * ry * sa, cy + sp * rx * ca + cp * ry * sa, -cp * rx * sa - sp * ry * ca, -sp * rx * sa + cp * ry * ca)
    };
    let mut a = th1;
    for k in 0..n {
        let (px, py, dx1, dy1) = pt(a);
        let (qx, qy, dx2, dy2) = pt(a + step);
        let (ex, ey) = if k == n - 1 { (x, y) } else { (qx, qy) };
        pb.cubic_to(px + t * dx1, py + t * dy1, qx - t * dx2, qy - t * dy2, ex, ey);
        a += step;
    }
}

// ---------------------------------------------------------------------------------------------
// Building the path / mask
// ---------------------------------------------------------------------------------------------

fn rrect(x: f32, y: f32, w: f32, h: f32, r: &[(f32, f32); 4]) -> Option<Path> {
    let mut r = *r;
    // Scale radii down so adjacent corners fit.
    let mut f = 1.0f32;
    let mut chk = |sum: f32, avail: f32| {
        if sum > avail && sum > 0.0 {
            f = f.min(avail / sum);
        }
    };
    chk(r[0].0 + r[1].0, w);
    chk(r[3].0 + r[2].0, w);
    chk(r[0].1 + r[3].1, h);
    chk(r[1].1 + r[2].1, h);
    for c in r.iter_mut() {
        c.0 *= f;
        c.1 *= f;
    }
    let [tl, tr, br, bl] = r;
    let k = KAPPA;
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl.0, y);
    pb.line_to(x + w - tr.0, y);
    pb.cubic_to(x + w - tr.0 + k * tr.0, y, x + w, y + tr.1 - k * tr.1, x + w, y + tr.1);
    pb.line_to(x + w, y + h - br.1);
    pb.cubic_to(x + w, y + h - br.1 + k * br.1, x + w - br.0 + k * br.0, y + h, x + w - br.0, y + h);
    pb.line_to(x + bl.0, y + h);
    pb.cubic_to(x + bl.0 - k * bl.0, y + h, x, y + h - bl.1 + k * bl.1, x, y + h - bl.1);
    pb.line_to(x, y + tl.1);
    pb.cubic_to(x, y + tl.1 - k * tl.1, x + tl.0 - k * tl.0, y, x + tl.0, y);
    pb.close();
    pb.finish()
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    rrect(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry, &[(rx, ry); 4])
}

/// The clip path in the element's local coordinate space (origin = border box top-left) plus its fill rule.
/// `None` means an empty clip (everything clipped).
pub fn build_path(cp: &ClipPath, w: f32, h: f32, border: [f32; 4], padding: [f32; 4]) -> Option<(Path, FillRule)> {
    let (rx0, ry0, rw, rh) = match cp.rb {
        RefBox::Border => (0.0, 0.0, w, h),
        RefBox::Padding => (border[3], border[0], w - border[1] - border[3], h - border[0] - border[2]),
        RefBox::Content => {
            let l = border[3] + padding[3];
            let t = border[0] + padding[0];
            (l, t, w - l - border[1] - padding[1], h - t - border[2] - padding[2])
        }
    };
    let (rw, rh) = (rw.max(0.0), rh.max(0.0));
    let res = |l: Len, basis: f32| l.resolve(basis).unwrap_or(0.0);
    let nz = FillRule::Winding;
    match &cp.shape {
        Shape::Inset(e, round) => {
            let (t, r, b, l) = (res(e[0], rh), res(e[1], rw), res(e[2], rh), res(e[3], rw));
            let (x, y) = (rx0 + l, ry0 + t);
            let (iw, ih) = (rw - l - r, rh - t - b);
            if iw <= 0.0 || ih <= 0.0 {
                return None;
            }
            let rad: [(f32, f32); 4] = std::array::from_fn(|i| (res(round[i].0, rw).max(0.0), res(round[i].1, rh).max(0.0)));
            rrect(x, y, iw, ih, &rad).map(|p| (p, nz))
        }
        Shape::Circle(r, c) => {
            let (cx, cy) = (rx0 + res(c.0, rw), ry0 + res(c.1, rh));
            let (dl, dr, dt, db) = ((cx - rx0).abs(), (rx0 + rw - cx).abs(), (cy - ry0).abs(), (ry0 + rh - cy).abs());
            let rad = match r {
                Radius::Len(l) => res(*l, ((rw * rw + rh * rh) / 2.0).sqrt()),
                Radius::ClosestSide => dl.min(dr).min(dt).min(db),
                Radius::FarthestSide => dl.max(dr).max(dt).max(db),
            };
            ellipse_path(cx, cy, rad, rad).map(|p| (p, nz))
        }
        Shape::Ellipse(rxr, ryr, c) => {
            let (cx, cy) = (rx0 + res(c.0, rw), ry0 + res(c.1, rh));
            let (dl, dr, dt, db) = ((cx - rx0).abs(), (rx0 + rw - cx).abs(), (cy - ry0).abs(), (ry0 + rh - cy).abs());
            let rx = match rxr {
                Radius::Len(l) => res(*l, rw),
                Radius::ClosestSide => dl.min(dr),
                Radius::FarthestSide => dl.max(dr),
            };
            let ry = match ryr {
                Radius::Len(l) => res(*l, rh),
                Radius::ClosestSide => dt.min(db),
                Radius::FarthestSide => dt.max(db),
            };
            ellipse_path(cx, cy, rx, ry).map(|p| (p, nz))
        }
        Shape::Polygon(eo, pts) => {
            let mut pb = PathBuilder::new();
            for (i, p) in pts.iter().enumerate() {
                let (x, y) = (rx0 + res(p.0, rw), ry0 + res(p.1, rh));
                if i == 0 {
                    pb.move_to(x, y);
                } else {
                    pb.line_to(x, y);
                }
            }
            pb.close();
            pb.finish().map(|p| (p, if *eo { FillRule::EvenOdd } else { nz }))
        }
        Shape::Path(eo, p) => p.clone().transform(Transform::from_translate(rx0, ry0)).map(|p| (p, if *eo { FillRule::EvenOdd } else { nz })),
        Shape::Rect(e) => {
            let (t, r, b, l) = (e[0].unwrap_or(0.0), e[1].unwrap_or(w), e[2].unwrap_or(h), e[3].unwrap_or(0.0));
            if r <= l || b <= t {
                return None;
            }
            let mut pb = PathBuilder::new();
            pb.push_rect(tiny_skia::Rect::from_ltrb(l, t, r, b)?);
            pb.finish().map(|p| (p, nz))
        }
    }
}

/// Coverage mask (canvas-sized) for the clip path, intersected with `base`. An empty path yields an all-zero mask.
#[allow(clippy::too_many_arguments)]
pub fn clip_mask(cp: &ClipPath, w: f32, h: f32, border: [f32; 4], padding: [f32; 4], ts: Transform, base: Option<&Mask>, cw: u32, ch: u32) -> Option<Mask> {
    let mut m = Mask::new(cw, ch)?;
    if let Some((path, rule)) = build_path(cp, w, h, border, padding) {
        m.fill_path(&path, rule, true, ts);
        if let Some(b) = base {
            for (x, y) in m.data_mut().iter_mut().zip(b.data().iter()) {
                *x = ((*x as u32 * *y as u32 + 127) / 255) as u8;
            }
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 100.0, vh: 100.0 }
    }

    #[test]
    fn parses_shapes() {
        assert!(parse_clip_path("circle(50% at 50% 50%)", &ctx()).unwrap().is_some());
        assert!(parse_clip_path("inset(10px 20px round 8px)", &ctx()).unwrap().is_some());
        assert!(parse_clip_path("polygon(evenodd, 0 0, 100% 0, 50% 100%)", &ctx()).unwrap().is_some());
        assert!(parse_clip_path("path('M0 0 L10 0 L10 10 Z')", &ctx()).unwrap().is_some());
        assert!(parse_clip_path("none", &ctx()).unwrap().is_none());
        assert!(parse_clip_path("bogus(1)", &ctx()).is_err());
    }

    #[test]
    fn arc_path_parses() {
        assert!(parse_svg_path("M10 10 a5 5 0 1 0 10 0 a5 5 0 1 0 -10 0z").is_some());
    }
}
