//! CSS gradient parsing and conversion to tiny-skia shaders.

use crate::css::{self, Len, LenCtx, Rgba, parse_angle, parse_color, parse_len, split_function, split_top};
use tiny_skia::{Color, GradientStop, LinearGradient, Point, RadialGradient, Shader, SpreadMode, Transform};

#[derive(Clone, Debug, PartialEq)]
pub struct ColorStop {
    pub color: Rgba,
    pub pos: Option<Len>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinDir {
    /// Radians, CSS convention: 0 = to top, clockwise.
    Angle(f32),
    /// `to <corner>`: (+1 right / -1 left, +1 bottom / -1 top).
    Corner(f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum RadSize {
    ClosestSide,
    ClosestCorner,
    FarthestSide,
    FarthestCorner,
    Explicit(Len, Option<Len>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gradient {
    Linear { dir: LinDir, stops: Vec<ColorStop>, repeating: bool },
    Radial { circle: bool, size: RadSize, pos: (Len, Len), stops: Vec<ColorStop>, repeating: bool },
}

pub fn is_gradient_fn(name: &str) -> bool {
    matches!(name, "linear-gradient" | "radial-gradient" | "repeating-linear-gradient" | "repeating-radial-gradient")
}

/// Parses `linear-gradient(...)`-style functions. Returns `None` for anything invalid.
pub fn parse_gradient(value: &str, ctx: &LenCtx, current: Rgba) -> Option<Gradient> {
    let (name, args) = split_function(value)?;
    let repeating = name.starts_with("repeating-");
    let kind = name.trim_start_matches("repeating-");
    let mut parts = split_top(args, ',');
    if parts.is_empty() {
        return None;
    }
    let first_is_color = |s: &str| split_top(s, ' ').first().is_some_and(|t| parse_color(t, current).is_some());
    match kind {
        "linear-gradient" => {
            let mut dir = LinDir::Angle(std::f32::consts::PI); // to bottom
            let first = parts[0].trim().to_ascii_lowercase();
            if let Some(rest) = first.strip_prefix("to ") {
                let mut sx = 0.0;
                let mut sy = 0.0;
                for w in rest.split_whitespace() {
                    match w {
                        "left" => sx = -1.0,
                        "right" => sx = 1.0,
                        "top" => sy = -1.0,
                        "bottom" => sy = 1.0,
                        _ => return None,
                    }
                }
                dir = match (sx, sy) {
                    (0.0, -1.0) => LinDir::Angle(0.0),
                    (1.0, 0.0) => LinDir::Angle(std::f32::consts::FRAC_PI_2),
                    (0.0, 1.0) => LinDir::Angle(std::f32::consts::PI),
                    (-1.0, 0.0) => LinDir::Angle(3.0 * std::f32::consts::FRAC_PI_2),
                    (x, y) if x != 0.0 && y != 0.0 => LinDir::Corner(x, y),
                    _ => return None,
                };
                parts.remove(0);
            } else if let Some(a) = parse_angle(&first) {
                dir = LinDir::Angle(a);
                parts.remove(0);
            } else if !first_is_color(&first) {
                return None;
            }
            let stops = parse_stops(&parts, ctx, current)?;
            Some(Gradient::Linear { dir, stops, repeating })
        }
        "radial-gradient" => {
            let mut circle = false;
            let mut size = RadSize::FarthestCorner;
            let mut pos = (Len::Pct(50.0), Len::Pct(50.0));
            let first = parts[0].trim().to_ascii_lowercase();
            if !first_is_color(&first) {
                let (shape_part, at_part) = match first.find(" at ").or_else(|| first.strip_prefix("at ").map(|_| 0)) {
                    Some(0) if first.starts_with("at ") => ("", &first[3..]),
                    Some(i) => (&first[..i], &first[i + 4..]),
                    None => (first.as_str(), ""),
                };
                let mut lens: Vec<Len> = vec![];
                for tok in shape_part.split_whitespace() {
                    match tok {
                        "circle" => circle = true,
                        "ellipse" => circle = false,
                        "closest-side" => size = RadSize::ClosestSide,
                        "closest-corner" => size = RadSize::ClosestCorner,
                        "farthest-side" => size = RadSize::FarthestSide,
                        "farthest-corner" => size = RadSize::FarthestCorner,
                        t => lens.push(parse_len(t, ctx)?),
                    }
                }
                match lens.as_slice() {
                    [] => {}
                    [a] => {
                        size = RadSize::Explicit(*a, None);
                        if matches!(a, Len::Px(_)) {
                            circle = true;
                        }
                    }
                    [a, b] => size = RadSize::Explicit(*a, Some(*b)),
                    _ => return None,
                }
                if !at_part.is_empty() {
                    pos = parse_position(at_part, ctx)?;
                }
                parts.remove(0);
            }
            let stops = parse_stops(&parts, ctx, current)?;
            Some(Gradient::Radial { circle, size, pos, stops, repeating })
        }
        _ => None,
    }
}

/// Parses a CSS `<position>` (1 or 2 components, keywords or lengths) into (x, y).
pub fn parse_position(s: &str, ctx: &LenCtx) -> Option<(Len, Len)> {
    let toks: Vec<String> = s.split_whitespace().map(|t| t.to_ascii_lowercase()).collect();
    let kw = |t: &str| -> Option<(Option<bool>, Len)> {
        // (Some(true)=horizontal-only keyword, Some(false)=vertical-only, None=either)
        Some(match t {
            "left" => (Some(true), Len::Pct(0.0)),
            "right" => (Some(true), Len::Pct(100.0)),
            "top" => (Some(false), Len::Pct(0.0)),
            "bottom" => (Some(false), Len::Pct(100.0)),
            "center" => (None, Len::Pct(50.0)),
            _ => return None,
        })
    };
    let one = |t: &str| -> Option<(Option<bool>, Len)> { kw(t).or_else(|| parse_len(t, ctx).map(|l| (None, l))) };
    match toks.len() {
        1 => {
            let (axis, l) = one(&toks[0])?;
            Some(match axis {
                Some(false) => (Len::Pct(50.0), l),
                _ => (l, Len::Pct(50.0)),
            })
        }
        2 => {
            let (a0, l0) = one(&toks[0])?;
            let (a1, l1) = one(&toks[1])?;
            // Allow `top left` ordering.
            if a0 == Some(false) || a1 == Some(true) {
                if a0 == Some(true) || a1 == Some(false) {
                    return None;
                }
                Some((l1, l0))
            } else {
                Some((l0, l1))
            }
        }
        _ => None,
    }
}

fn parse_stops(parts: &[&str], ctx: &LenCtx, current: Rgba) -> Option<Vec<ColorStop>> {
    let mut stops = Vec::new();
    for p in parts {
        let toks = split_top(p, ' ');
        if toks.is_empty() {
            return None;
        }
        // A bare length is a color hint; ignored.
        if toks.len() == 1 && parse_color(toks[0], current).is_none() && parse_len(toks[0], ctx).is_some() {
            continue;
        }
        let color = parse_color(toks[0], current)?;
        if toks.len() == 1 {
            stops.push(ColorStop { color, pos: None });
        } else {
            for t in &toks[1..] {
                let l = parse_len(t, ctx)?;
                if l == Len::Auto {
                    return None;
                }
                stops.push(ColorStop { color, pos: Some(l) });
            }
        }
    }
    if stops.is_empty() { None } else { Some(stops) }
}

/// Resolves positions to fractions of the gradient line (`line_len` px) and applies the CSS fix-up rules.
pub fn resolve_stops(stops: &[ColorStop], line_len: f32) -> Vec<(f32, Rgba)> {
    let n = stops.len();
    let mut pos: Vec<Option<f32>> = stops
        .iter()
        .map(|s| match s.pos {
            Some(Len::Px(p)) if line_len > 0.0 => Some(p / line_len),
            Some(Len::Pct(p)) => Some(p / 100.0),
            _ => None,
        })
        .collect();
    if pos[0].is_none() {
        pos[0] = Some(0.0);
    }
    if pos[n - 1].is_none() {
        pos[n - 1] = Some(1.0f32.max(pos[..n - 1].iter().flatten().copied().fold(f32::MIN, f32::max)));
    }
    // Monotonic clamp.
    let mut max_so_far = f32::MIN;
    for p in pos.iter_mut().flatten() {
        if *p < max_so_far {
            *p = max_so_far;
        }
        max_so_far = *p;
    }
    // Distribute missing positions evenly.
    let mut i = 0;
    while i < n {
        if pos[i].is_none() {
            let start = i - 1;
            let mut end = i;
            while pos[end].is_none() {
                end += 1;
            }
            let (a, b) = (pos[start].unwrap(), pos[end].unwrap());
            let steps = (end - start) as f32;
            for (k, slot) in pos[start + 1..end].iter_mut().enumerate() {
                *slot = Some(a + (b - a) * (k + 1) as f32 / steps);
            }
            i = end;
        }
        i += 1;
    }
    stops.iter().zip(pos).map(|(s, p)| (p.unwrap(), s.color)).collect()
}

/// Expands stops so that tiny-skia's straight-alpha interpolation approximates CSS premultiplied interpolation.
fn to_skia_stops(stops: &[(f32, Rgba)]) -> Vec<GradientStop> {
    let mut out = Vec::with_capacity(stops.len());
    for (i, &(p, c)) in stops.iter().enumerate() {
        if i > 0 {
            let (p0, c0) = stops[i - 1];
            if (c0.a - c.a).abs() > 1e-3 && p > p0 {
                const N: usize = 10;
                for k in 1..N {
                    let t = k as f32 / N as f32;
                    let a = c0.a + (c.a - c0.a) * t;
                    let (pr, pg, pb) = (
                        c0.r * c0.a + (c.r * c.a - c0.r * c0.a) * t,
                        c0.g * c0.a + (c.g * c.a - c0.g * c0.a) * t,
                        c0.b * c0.a + (c.b * c.a - c0.b * c0.a) * t,
                    );
                    let m = if a > 1e-6 { 1.0 / a } else { 0.0 };
                    let mid = Rgba { r: pr * m, g: pg * m, b: pb * m, a };
                    out.push(GradientStop::new(p0 + (p - p0) * t, mid.to_skia()));
                }
            }
        }
        // For fully transparent stops, borrow a neighbor's RGB so there is no gray fringe.
        let mut col = c;
        if c.a <= 1e-6 {
            if let Some(&(_, n)) = stops.get(i.wrapping_sub(1)).filter(|(_, n)| n.a > 0.0).or_else(|| stops.get(i + 1).filter(|(_, n)| n.a > 0.0)) {
                col = Rgba { r: n.r, g: n.g, b: n.b, a: 0.0 };
            }
        }
        out.push(GradientStop::new(p.clamp(0.0, 1.0), col.to_skia()));
    }
    out
}

/// Gradient line geometry for a linear gradient in a `w`x`h` box: (start, end, length).
pub fn linear_line(dir: &LinDir, w: f32, h: f32) -> (Point, Point, f32) {
    let (dx, dy) = match dir {
        LinDir::Angle(a) => (a.sin(), -a.cos()),
        LinDir::Corner(sx, sy) => {
            let (x, y) = (sx * h, sy * w);
            let l = (x * x + y * y).sqrt().max(1e-6);
            (x / l, y / l)
        }
    };
    let len = (w * dx).abs() + (h * dy).abs();
    let (cx, cy) = (w / 2.0, h / 2.0);
    (Point::from_xy(cx - dx * len / 2.0, cy - dy * len / 2.0), Point::from_xy(cx + dx * len / 2.0, cy + dy * len / 2.0), len)
}

/// Builds a shader in the local coordinate space of a `w`x`h` gradient box.
pub fn build_shader(g: &Gradient, w: f32, h: f32, ctx: &LenCtx) -> Option<Shader<'static>> {
    let _ = ctx;
    match g {
        Gradient::Linear { dir, stops, repeating } => {
            let (s, e, len) = linear_line(dir, w, h);
            let resolved = resolve_stops(stops, len);
            let (start, end, resolved, mode) = if *repeating { repeat_window(s, e, resolved) } else { (s, e, resolved, SpreadMode::Pad) };
            if (start.x - end.x).abs() < 1e-4 && (start.y - end.y).abs() < 1e-4 {
                return Some(Shader::SolidColor(resolved.last()?.1.to_skia()));
            }
            LinearGradient::new(start, end, to_skia_stops(&resolved), mode, Transform::identity())
        }
        Gradient::Radial { circle, size, pos, stops, repeating } => {
            let cx = pos.0.resolve(w).unwrap_or(w / 2.0);
            let cy = pos.1.resolve(h).unwrap_or(h / 2.0);
            let (dl, dr, dt, db) = (cx.abs(), (w - cx).abs(), cy.abs(), (h - cy).abs());
            let (rx, ry) = match size {
                RadSize::Explicit(a, b) => {
                    let rx = a.resolve(w).unwrap_or(0.0);
                    let ry = b.and_then(|b| b.resolve(h)).unwrap_or(rx);
                    if *circle { (rx, rx) } else { (rx, ry) }
                }
                RadSize::ClosestSide | RadSize::FarthestSide => {
                    let far = matches!(size, RadSize::FarthestSide);
                    let pick = |a: f32, b: f32| if far { a.max(b) } else { a.min(b) };
                    let (rx, ry) = (pick(dl, dr), pick(dt, db));
                    if *circle {
                        let r = if far { rx.max(ry) } else { rx.min(ry) };
                        (r, r)
                    } else {
                        (rx, ry)
                    }
                }
                RadSize::ClosestCorner | RadSize::FarthestCorner => {
                    let far = matches!(size, RadSize::FarthestCorner);
                    let pick = |a: f32, b: f32| if far { a.max(b) } else { a.min(b) };
                    let (sx, sy) = (pick(dl, dr), pick(dt, db));
                    if *circle {
                        let r = (sx * sx + sy * sy).sqrt();
                        (r, r)
                    } else {
                        // Ellipse with the aspect of the matching *-side ellipse passing through the corner.
                        let (ax, ay) = if far { (sx, sy) } else { (dl.min(dr), dt.min(db)) };
                        let k = std::f32::consts::SQRT_2;
                        (ax * k, ay * k)
                    }
                }
            };
            let (rx, ry) = (rx.max(1e-3), ry.max(1e-3));
            let resolved = resolve_stops(stops, rx);
            let (mut r0, mut r1, resolved, mode) = (0.0f32, 1.0f32, resolved, if *repeating { SpreadMode::Repeat } else { SpreadMode::Pad });
            let (resolved, mode) = if *repeating {
                let first = resolved.first()?.0;
                let last = resolved.last()?.0;
                if last - first < 1e-4 {
                    return Some(Shader::SolidColor(resolved.last()?.1.to_skia()));
                }
                r0 = first;
                r1 = last;
                (resolved.iter().map(|&(p, c)| ((p - first) / (last - first), c)).collect::<Vec<_>>(), mode)
            } else {
                (resolved, mode)
            };
            let t = Transform::from_translate(cx, cy).pre_scale(rx, ry);
            RadialGradient::new(Point::from_xy(0.0, 0.0), r0, Point::from_xy(0.0, 0.0), r1.max(r0 + 1e-4), to_skia_stops(&resolved), mode, t)
        }
    }
}

fn repeat_window(s: Point, e: Point, stops: Vec<(f32, Rgba)>) -> (Point, Point, Vec<(f32, Rgba)>, SpreadMode) {
    let first = stops.first().map(|x| x.0).unwrap_or(0.0);
    let last = stops.last().map(|x| x.0).unwrap_or(1.0);
    if last - first < 1e-4 {
        return (s, e, stops, SpreadMode::Pad);
    }
    let lerp = |t: f32| Point::from_xy(s.x + (e.x - s.x) * t, s.y + (e.y - s.y) * t);
    let norm = stops.iter().map(|&(p, c)| ((p - first) / (last - first), c)).collect();
    (lerp(first), lerp(last), norm, SpreadMode::Repeat)
}

#[allow(dead_code)]
fn _unused(_: Color, _: css::Len) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 100.0, vh: 100.0 }
    }

    #[test]
    fn parses_linear() {
        let g = parse_gradient("linear-gradient(135deg, #0d1117 0%, rgba(1,2,3,.5) 55%, red 140%)", &ctx(), Rgba::BLACK).unwrap();
        match g {
            Gradient::Linear { dir, stops, .. } => {
                assert!(matches!(dir, LinDir::Angle(a) if (a - 135f32.to_radians()).abs() < 1e-5));
                assert_eq!(stops.len(), 3);
                assert_eq!(stops[2].pos, Some(Len::Pct(140.0)));
            }
            _ => panic!(),
        }
        assert!(matches!(
            parse_gradient("linear-gradient(to top right, red, blue)", &ctx(), Rgba::BLACK),
            Some(Gradient::Linear { dir: LinDir::Corner(x, y), .. }) if x == 1.0 && y == -1.0
        ));
        assert!(matches!(
            parse_gradient("linear-gradient(red, blue)", &ctx(), Rgba::BLACK),
            Some(Gradient::Linear { dir: LinDir::Angle(a), .. }) if (a - std::f32::consts::PI).abs() < 1e-5
        ));
        assert!(parse_gradient("linear-gradient(banana)", &ctx(), Rgba::BLACK).is_none());
    }

    #[test]
    fn parses_radial() {
        let g = parse_gradient("radial-gradient(circle at 30% 20%, red, blue 80%)", &ctx(), Rgba::BLACK).unwrap();
        match g {
            Gradient::Radial { circle, pos, stops, .. } => {
                assert!(circle);
                assert_eq!(pos, (Len::Pct(30.0), Len::Pct(20.0)));
                assert_eq!(stops.len(), 2);
            }
            _ => panic!(),
        }
        assert!(matches!(parse_gradient("radial-gradient(red, blue)", &ctx(), Rgba::BLACK), Some(Gradient::Radial { circle: false, .. })));
    }

    #[test]
    fn stop_fixup() {
        let c = |r| Rgba { r, g: 0.0, b: 0.0, a: 1.0 };
        let stops = vec![
            ColorStop { color: c(0.0), pos: None },
            ColorStop { color: c(0.5), pos: None },
            ColorStop { color: c(1.0), pos: None },
        ];
        let r = resolve_stops(&stops, 100.0);
        assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0.0, 0.5, 1.0]);
        let stops = vec![
            ColorStop { color: c(0.0), pos: Some(Len::Pct(50.0)) },
            ColorStop { color: c(1.0), pos: Some(Len::Px(10.0)) },
        ];
        let r = resolve_stops(&stops, 100.0);
        assert!((r[1].0 - 0.5).abs() < 1e-6); // clamped to be monotonic
    }

    #[test]
    fn linear_geometry() {
        let (s, e, len) = linear_line(&LinDir::Angle(std::f32::consts::FRAC_PI_2), 200.0, 100.0);
        assert!((len - 200.0).abs() < 1e-3 && s.x.abs() < 1e-3 && (e.x - 200.0).abs() < 1e-3);
        let (_, _, len) = linear_line(&LinDir::Angle(135f32.to_radians()), 100.0, 100.0);
        assert!((len - 141.42).abs() < 0.1);
    }

    #[test]
    fn builds_shaders() {
        let g = parse_gradient("radial-gradient(circle, rgba(255,0,0,0), blue)", &ctx(), Rgba::BLACK).unwrap();
        assert!(build_shader(&g, 100.0, 50.0, &ctx()).is_some());
        let g = parse_gradient("repeating-linear-gradient(45deg, red 0 10px, blue 10px 20px)", &ctx(), Rgba::BLACK).unwrap();
        assert!(build_shader(&g, 100.0, 50.0, &ctx()).is_some());
    }
}
