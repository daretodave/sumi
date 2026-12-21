//! SVG path data / number list / transform list parsing (own implementation, from the SVG 1.1 grammar).

use tiny_skia::{Path, PathBuilder, Transform};

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
            self.i += 1;
        }
    }
    fn skip_sep(&mut self) {
        self.skip_ws();
        if self.i < self.b.len() && self.b[self.i] == b',' {
            self.i += 1;
            self.skip_ws();
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    /// Reads a number such as `-.5e-3`; compact forms like `.5.5` and `1-2` are handled.
    fn number(&mut self) -> Option<f32> {
        self.skip_ws();
        let s = self.i;
        let mut j = s;
        let b = self.b;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let d0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let mut digits = j - d0;
        if j < b.len() && b[j] == b'.' {
            j += 1;
            let f0 = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            digits += j - f0;
        }
        if digits == 0 {
            return None;
        }
        if j < b.len() && (b[j] == b'e' || b[j] == b'E') {
            let mut k = j + 1;
            if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                k += 1;
            }
            let e0 = k;
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            if k > e0 {
                j = k;
            }
        }
        let v: f32 = std::str::from_utf8(&b[s..j]).ok()?.parse().ok()?;
        self.i = j;
        Some(v)
    }
    fn flag(&mut self) -> Option<bool> {
        self.skip_ws();
        let c = self.peek()?;
        if c == b'0' || c == b'1' {
            self.i += 1;
            Some(c == b'1')
        } else {
            None
        }
    }
    fn at_number(&mut self) -> bool {
        self.skip_ws();
        matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == b'.' || c == b'-' || c == b'+')
    }
}

/// Parses a whitespace/comma separated list of numbers (stops at the first malformed token).
pub fn parse_numbers(s: &str) -> Vec<f32> {
    let mut sc = Scan { b: s.as_bytes(), i: 0 };
    let mut out = vec![];
    while let Some(v) = sc.number() {
        out.push(v);
        sc.skip_sep();
    }
    out
}

/// Parses a transform list (`translate(1 2) rotate(45)`); CSS-style `deg`/`px` suffixes are tolerated.
pub fn parse_transform(s: &str) -> Option<Transform> {
    let mut t = Transform::identity();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = rest.find(')')?;
        if close < open {
            return None;
        }
        let name = rest[..open].trim().trim_start_matches(',').trim().to_ascii_lowercase();
        let args_s: String = rest[open + 1..close]
            .replace("deg", "")
            .replace("px", "");
        let a = parse_numbers(&args_s);
        let m = match (name.as_str(), a.len()) {
            ("matrix", 6) => Transform::from_row(a[0], a[1], a[2], a[3], a[4], a[5]),
            ("translate", 1) => Transform::from_translate(a[0], 0.0),
            ("translate", 2) => Transform::from_translate(a[0], a[1]),
            ("translatex", 1) => Transform::from_translate(a[0], 0.0),
            ("translatey", 1) => Transform::from_translate(0.0, a[0]),
            ("scale", 1) => Transform::from_scale(a[0], a[0]),
            ("scale", 2) => Transform::from_scale(a[0], a[1]),
            ("scalex", 1) => Transform::from_scale(a[0], 1.0),
            ("scaley", 1) => Transform::from_scale(1.0, a[0]),
            ("rotate", 1) => Transform::from_rotate(a[0]),
            ("rotate", 3) => Transform::from_rotate_at(a[0], a[1], a[2]),
            ("skewx", 1) => Transform::from_row(1.0, 0.0, a[0].to_radians().tan(), 1.0, 0.0, 0.0),
            ("skewy", 1) => Transform::from_row(1.0, a[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0),
            _ => return None,
        };
        t = t.pre_concat(m);
        rest = rest[close + 1..].trim_start().trim_start_matches(',').trim_start();
    }
    Some(t)
}

/// Elliptical arc endpoint form -> cubic Béziers appended to `pb` (current point is `(x0, y0)`).
#[allow(clippy::too_many_arguments)]
fn arc_to(pb: &mut PathBuilder, x0: f32, y0: f32, rx: f32, ry: f32, rot_deg: f32, large: bool, sweep: bool, x: f32, y: f32) {
    if (x0 == x && y0 == y) || !(x0.is_finite() && y0.is_finite() && x.is_finite() && y.is_finite()) {
        return;
    }
    let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
    if rx == 0.0 || ry == 0.0 {
        pb.line_to(x, y);
        return;
    }
    let phi = (rot_deg as f64).to_radians();
    let (sp, cp) = phi.sin_cos();
    let (dx2, dy2) = ((x0 as f64 - x as f64) / 2.0, (y0 as f64 - y as f64) / 2.0);
    let x1p = cp * dx2 + sp * dy2;
    let y1p = -sp * dx2 + cp * dy2;
    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 {
        let k = lam.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep {
        co = -co;
    }
    let cxp = co * rx * y1p / ry;
    let cyp = -co * ry * x1p / rx;
    let cx = cp * cxp - sp * cyp + (x0 as f64 + x as f64) / 2.0;
    let cy = sp * cxp + cp * cyp + (y0 as f64 + y as f64) / 2.0;
    let ang = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let l = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = (dot / l).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let th1 = ang(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dth = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
    if !sweep && dth > 0.0 {
        dth -= std::f64::consts::TAU;
    } else if sweep && dth < 0.0 {
        dth += std::f64::consts::TAU;
    }
    let n = (dth.abs() / (std::f64::consts::FRAC_PI_2 + 1e-6)).ceil().max(1.0) as usize;
    let step = dth / n as f64;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let pt = |th: f64| -> (f64, f64, f64, f64) {
        let (s, c) = th.sin_cos();
        // point and derivative direction on the rotated ellipse
        (cx + rx * c * cp - ry * s * sp, cy + rx * c * sp + ry * s * cp, -rx * s * cp - ry * c * sp, -rx * s * sp + ry * c * cp)
    };
    let mut th = th1;
    for i in 0..n {
        let (ax, ay, adx, ady) = pt(th);
        let th2 = th + step;
        let (bx, by, bdx, bdy) = pt(th2);
        let (ex, ey) = if i == n - 1 { (x as f64, y as f64) } else { (bx, by) };
        pb.cubic_to((ax + t * adx) as f32, (ay + t * ady) as f32, (bx - t * bdx) as f32, (by - t * bdy) as f32, ex as f32, ey as f32);
        th = th2;
    }
}

/// Parses SVG path data. On a syntax error the path built so far is returned (per the SVG error handling rules).
pub fn parse_path(d: &str) -> Option<Path> {
    let mut sc = Scan { b: d.as_bytes(), i: 0 };
    let mut pb = PathBuilder::new();
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut lcx, mut lcy) = (0.0f32, 0.0f32); // last control point
    let mut last = b' ';
    let mut cmd = 0u8;
    let mut first = true;
    macro_rules! num {
        () => {
            match sc.number() {
                Some(v) => {
                    sc.skip_sep();
                    v
                }
                None => break,
            }
        };
    }
    loop {
        sc.skip_ws();
        let Some(c) = sc.peek() else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            sc.i += 1;
        } else if cmd == 0 || cmd == b'z' || cmd == b'Z' || !sc.at_number() {
            break;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        if first && cmd != b'M' && cmd != b'm' {
            break;
        }
        first = false;
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let x = num!() + ox;
                let y = num!() + oy;
                pb.move_to(x, y);
                (cx, cy, sx, sy) = (x, y, x, y);
            }
            b'L' => {
                let x = num!() + ox;
                let y = num!() + oy;
                pb.line_to(x, y);
                (cx, cy) = (x, y);
            }
            b'H' => {
                let x = num!() + ox;
                pb.line_to(x, cy);
                cx = x;
            }
            b'V' => {
                let y = num!() + oy;
                pb.line_to(cx, y);
                cy = y;
            }
            b'C' => {
                let (x1, y1) = (num!() + ox, num!() + oy);
                let (x2, y2) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                pb.cubic_to(x1, y1, x2, y2, x, y);
                (lcx, lcy, cx, cy) = (x2, y2, x, y);
            }
            b'S' => {
                let (x1, y1) = if matches!(last, b'C' | b'S') { (2.0 * cx - lcx, 2.0 * cy - lcy) } else { (cx, cy) };
                let (x2, y2) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                pb.cubic_to(x1, y1, x2, y2, x, y);
                (lcx, lcy, cx, cy) = (x2, y2, x, y);
            }
            b'Q' => {
                let (x1, y1) = (num!() + ox, num!() + oy);
                let (x, y) = (num!() + ox, num!() + oy);
                pb.quad_to(x1, y1, x, y);
                (lcx, lcy, cx, cy) = (x1, y1, x, y);
            }
            b'T' => {
                let (x1, y1) = if matches!(last, b'Q' | b'T') { (2.0 * cx - lcx, 2.0 * cy - lcy) } else { (cx, cy) };
                let (x, y) = (num!() + ox, num!() + oy);
                pb.quad_to(x1, y1, x, y);
                (lcx, lcy, cx, cy) = (x1, y1, x, y);
            }
            b'A' => {
                let rx = num!();
                let ry = num!();
                let rot = num!();
                let Some(large) = sc.flag() else { break };
                sc.skip_sep();
                let Some(sweep) = sc.flag() else { break };
                sc.skip_sep();
                let x = num!() + ox;
                let y = num!() + oy;
                arc_to(&mut pb, cx, cy, rx, ry, rot, large, sweep, x, y);
                (cx, cy) = (x, y);
            }
            b'Z' => {
                pb.close();
                (cx, cy) = (sx, sy);
            }
            _ => break,
        }
        last = cmd.to_ascii_uppercase();
    }
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_numbers() {
        assert_eq!(parse_numbers(".5.5-1e-3 4,5"), vec![0.5, 0.5, -0.001, 4.0, 5.0]);
        assert_eq!(parse_numbers("1-2"), vec![1.0, -2.0]);
    }

    #[test]
    fn paths() {
        let p = parse_path("M10 10h10v10H10z").unwrap();
        let b = p.bounds();
        assert_eq!((b.left(), b.top(), b.right(), b.bottom()), (10.0, 10.0, 20.0, 20.0));
        let p = parse_path("M0 0a10 10 0 1 1 20 0a10 10 0 1 1-20 0").unwrap();
        let b = p.bounds();
        assert!((b.top() + 10.0).abs() < 0.1 && (b.bottom() - 10.0).abs() < 0.1, "{b:?}");
        let p = parse_path("M1 1 2 2 3 3").unwrap();
        assert_eq!(p.len(), 3);
        assert!(parse_path("L 1 1").is_none());
    }

    #[test]
    fn transforms() {
        let t = parse_transform("translate(10,20) scale(2)").unwrap();
        assert_eq!((t.sx, t.tx, t.ty), (2.0, 10.0, 20.0));
        assert!(parse_transform("bogus(1)").is_none());
    }
}
