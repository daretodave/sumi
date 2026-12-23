//! css-extra: relative color syntax and two-color mixing in a named space (child of `colors`).

use super::*;

/// Mixes `a` and `b` (weight `t` of b) in `spec` (`in oklch [longer hue]`), premultiplied.
pub fn mix2(spec: &str, a: Rgba, b: Rgba, t: f32) -> Option<Rgba> {
    let f = |c: Rgba| format!("color(srgb {} {} {} / {})", c.r, c.g, c.b, c.a);
    let args = format!("{}, {} {}%, {} {}%", spec, f(a), ((1.0 - t) * 100.0).max(0.0), f(b), t * 100.0);
    color_mix(&args, a)
}

struct Ev<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a [(&'static str, f32)],
    pct: f32,
}

impl Ev<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn expr(&mut self) -> Option<f32> {
        let mut v = self.term()?;
        loop {
            self.ws();
            match self.peek() {
                Some(b'+') => {
                    self.i += 1;
                    v += self.term()?;
                }
                Some(b'-') => {
                    self.i += 1;
                    v -= self.term()?;
                }
                _ => return Some(v),
            }
        }
    }
    fn term(&mut self) -> Option<f32> {
        let mut v = self.factor()?;
        loop {
            self.ws();
            match self.peek() {
                Some(b'*') => {
                    self.i += 1;
                    v *= self.factor()?;
                }
                Some(b'/') => {
                    self.i += 1;
                    v /= self.factor()?;
                }
                _ => return Some(v),
            }
        }
    }
    fn args(&mut self) -> Option<Vec<f32>> {
        let mut out = vec![self.expr()?];
        loop {
            self.ws();
            match self.peek()? {
                b',' => {
                    self.i += 1;
                    out.push(self.expr()?);
                }
                b')' => {
                    self.i += 1;
                    return Some(out);
                }
                _ => return None,
            }
        }
    }
    fn factor(&mut self) -> Option<f32> {
        self.ws();
        let c = self.peek()?;
        match c {
            b'-' => {
                self.i += 1;
                Some(-self.factor()?)
            }
            b'+' => {
                self.i += 1;
                self.factor()
            }
            b'(' => {
                self.i += 1;
                let v = self.expr()?;
                self.ws();
                if self.peek()? != b')' {
                    return None;
                }
                self.i += 1;
                Some(v)
            }
            b'0'..=b'9' | b'.' => {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                    self.i += 1;
                }
                // exponent
                let n: f32 = std::str::from_utf8(&self.s[st..self.i]).ok()?.parse().ok()?;
                let us = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphabetic() || self.s[self.i] == b'%') {
                    self.i += 1;
                }
                let unit = std::str::from_utf8(&self.s[us..self.i]).ok()?.to_ascii_lowercase();
                Some(match unit.as_str() {
                    "" | "deg" => n,
                    "%" => n / 100.0 * self.pct,
                    "turn" => n * 360.0,
                    "rad" => n.to_degrees(),
                    "grad" => n * 0.9,
                    _ => return None,
                })
            }
            c if c.is_ascii_alphabetic() => {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'-') {
                    self.i += 1;
                }
                let id = std::str::from_utf8(&self.s[st..self.i]).ok()?.to_ascii_lowercase();
                if self.peek() == Some(b'(') {
                    self.i += 1;
                    let a = self.args()?;
                    return match id.as_str() {
                        "calc" => a.first().copied(),
                        "min" => a.into_iter().reduce(f32::min),
                        "max" => a.into_iter().reduce(f32::max),
                        "abs" => a.first().map(|v| v.abs()),
                        "clamp" if a.len() == 3 => Some(a[1].max(a[0]).min(a[2])),
                        _ => None,
                    };
                }
                match id.as_str() {
                    "pi" => Some(std::f32::consts::PI),
                    "e" => Some(std::f32::consts::E),
                    "none" => Some(0.0),
                    _ => self.vars.iter().find(|(n, _)| *n == id).map(|(_, v)| *v),
                }
            }
            _ => None,
        }
    }
}

fn eval(s: &str, vars: &[(&'static str, f32)], pct: f32) -> Option<f32> {
    let mut e = Ev { s: s.trim().as_bytes(), i: 0, vars, pct };
    let v = e.expr()?;
    e.ws();
    if e.i == e.s.len() && v.is_finite() { Some(v) } else { None }
}

/// `rgb(from <color> r g b / alpha)` and friends. `None` = not a relative color.
pub fn parse_relative(t: &str, current: Rgba) -> Option<Option<Rgba>> {
    let (name, args) = split_function(t)?;
    let args = args.trim();
    if args.len() < 5 || !args[..4].eq_ignore_ascii_case("from") || !args.as_bytes()[4].is_ascii_whitespace() {
        return None;
    }
    Some(relative(&name, args[4..].trim(), current))
}

fn relative(name: &str, args: &str, current: Rgba) -> Option<Rgba> {
    let (main, alpha_src) = match split_top(args, '/').as_slice() {
        [m] => (m.to_string(), None),
        [m, a] => (m.to_string(), Some(a.to_string())),
        _ => return None,
    };
    let toks = split_top(&main, ' ');
    let origin = parse_color(toks.first()?, current)?;
    let mut rest: Vec<&str> = toks[1..].to_vec();
    // (space, channel names, percentage references, output scale)
    let (space, names, refs, scale): (Space, [&'static str; 3], [f32; 3], f32) = match name {
        "rgb" | "rgba" => (Space::Srgb, ["r", "g", "b"], [255.0; 3], 255.0),
        "hsl" | "hsla" => (Space::Hsl, ["h", "s", "l"], [360.0, 100.0, 100.0], 1.0),
        "hwb" => (Space::Hwb, ["h", "w", "b"], [360.0, 100.0, 100.0], 1.0),
        "lab" => (Space::Lab, ["l", "a", "b"], [100.0, 125.0, 125.0], 1.0),
        "lch" => (Space::Lch, ["l", "c", "h"], [100.0, 150.0, 360.0], 1.0),
        "oklab" => (Space::Oklab, ["l", "a", "b"], [1.0, 0.4, 0.4], 1.0),
        "oklch" => (Space::Oklch, ["l", "c", "h"], [1.0, 0.4, 360.0], 1.0),
        "color" => {
            if rest.is_empty() {
                return None;
            }
            let sp = rest.remove(0).to_ascii_lowercase();
            match sp.as_str() {
                "xyz" | "xyz-d65" => (Space::Xyz, ["x", "y", "z"], [1.0; 3], 1.0),
                "xyz-d50" => (Space::Xyz50, ["x", "y", "z"], [1.0; 3], 1.0),
                "srgb-linear" => (Space::SrgbLinear, ["r", "g", "b"], [1.0; 3], 1.0),
                "srgb" | "display-p3" | "a98-rgb" | "rec2020" | "prophoto-rgb" => (Space::Srgb, ["r", "g", "b"], [1.0; 3], 1.0),
                _ => return None,
            }
        }
        _ => return None,
    };
    if rest.len() != 3 {
        return None;
    }
    let base = space.from_rgb([origin.r, origin.g, origin.b]);
    let comps = [base[0] * scale, base[1] * scale, base[2] * scale];
    let vars = [(names[0], comps[0]), (names[1], comps[1]), (names[2], comps[2]), ("alpha", origin.a)];
    let mut out = [0.0f32; 3];
    for k in 0..3 {
        out[k] = eval(rest[k], &vars, refs[k])?;
    }
    let alpha = match alpha_src {
        Some(a) => eval(&a, &vars, 1.0)?,
        None => origin.a,
    };
    let rgb = space.to_rgb([out[0] / scale, out[1] / scale, out[2] / scale]);
    Some(Rgba { r: rgb[0].clamp(0.0, 1.0), g: rgb[1].clamp(0.0, 1.0), b: rgb[2].clamp(0.0, 1.0), a: alpha.clamp(0.0, 1.0) })
}
