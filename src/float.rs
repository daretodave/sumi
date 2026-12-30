//! float: CSS floats (standards mode only). Style data + parsing, shape-outside geometry and the per-line slot breaker.
//! The layout integration lives in `floatlay.rs` (a child of `standards`).

use crate::css::{parse_len, Len, LenCtx};
use crate::layout::inline::{Atom, AtomKind};
use crate::style::Style;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Left,
    Right,
}

/// Reference box of `shape-outside`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RefBox {
    Margin,
    Border,
    Padding,
    Content,
}

#[derive(Clone, Debug)]
pub enum Geom {
    None,
    /// radius: None = closest-side, Some(Err(())) = farthest-side
    Circle { r: Rad, cx: Len, cy: Len },
    Ellipse { rx: Rad, ry: Rad, cx: Len, cy: Len },
    Inset { t: Len, r: Len, b: Len, l: Len },
    Polygon(Vec<(Len, Len)>),
}

#[derive(Clone, Copy, Debug)]
pub enum Rad {
    Len(Len),
    Closest,
    Farthest,
}

#[derive(Clone, Debug)]
pub struct FloatStyle {
    pub float: Option<Side>,
    pub clear_left: bool,
    pub clear_right: bool,
    pub geom: Geom,
    pub refbox: RefBox,
    pub shape_margin: Len,
}

impl Default for FloatStyle {
    fn default() -> Self {
        FloatStyle { float: None, clear_left: false, clear_right: false, geom: Geom::None, refbox: RefBox::Margin, shape_margin: Len::Px(0.0) }
    }
}

/// Style hook: float, clear, shape-outside, shape-margin.
pub fn apply(s: &mut Style, name: &str, value: &str, lctx: &LenCtx) -> bool {
    let v = value.trim().to_ascii_lowercase();
    match name {
        "float" => {
            let f = match v.as_str() {
                "left" | "inline-start" => Some(Side::Left),
                "right" | "inline-end" => Some(Side::Right),
                "none" => None,
                _ => return true,
            };
            Rc::make_mut(s.flt.get_or_insert_with(Default::default)).float = f;
            true
        }
        "clear" => {
            let (l, r) = match v.as_str() {
                "left" | "inline-start" => (true, false),
                "right" | "inline-end" => (false, true),
                "both" => (true, true),
                "none" => (false, false),
                _ => return true,
            };
            let f = Rc::make_mut(s.flt.get_or_insert_with(Default::default));
            f.clear_left = l;
            f.clear_right = r;
            true
        }
        "shape-margin" => {
            if let Some(l) = parse_len(&v, lctx) {
                Rc::make_mut(s.flt.get_or_insert_with(Default::default)).shape_margin = l;
            }
            true
        }
        "shape-outside" => {
            let (g, rb) = parse_shape(&v, lctx);
            let f = Rc::make_mut(s.flt.get_or_insert_with(Default::default));
            f.geom = g;
            f.refbox = rb;
            true
        }
        _ => false,
    }
}

fn split_top(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push(c)
            }
            ')' => {
                depth -= 1;
                cur.push(c)
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn pos_len(t: &str, lctx: &LenCtx, horiz: bool) -> Option<Len> {
    match t {
        "left" | "top" => Some(Len::Pct(0.0)),
        "center" => Some(Len::Pct(50.0)),
        "right" | "bottom" => Some(Len::Pct(100.0)),
        _ => {
            let _ = horiz;
            parse_len(t, lctx)
        }
    }
}

/// "x y" tokens of a `at` position.
fn parse_pos(toks: &[String], lctx: &LenCtx) -> (Len, Len) {
    let mut x = Len::Pct(50.0);
    let mut y = Len::Pct(50.0);
    match toks.len() {
        1 => {
            let t = toks[0].as_str();
            if t == "top" || t == "bottom" {
                y = pos_len(t, lctx, false).unwrap_or(y);
            } else {
                x = pos_len(t, lctx, true).unwrap_or(x);
            }
        }
        n if n >= 2 => {
            let (a, b) = (toks[0].as_str(), toks[1].as_str());
            if a == "top" || a == "bottom" || b == "left" || b == "right" {
                y = pos_len(a, lctx, false).unwrap_or(y);
                x = pos_len(b, lctx, true).unwrap_or(x);
            } else {
                x = pos_len(a, lctx, true).unwrap_or(x);
                y = pos_len(b, lctx, false).unwrap_or(y);
            }
        }
        _ => {}
    }
    (x, y)
}

fn rad(t: &str, lctx: &LenCtx) -> Rad {
    match t {
        "closest-side" => Rad::Closest,
        "farthest-side" => Rad::Farthest,
        _ => parse_len(t, lctx).map(Rad::Len).unwrap_or(Rad::Closest),
    }
}

fn parse_shape(v: &str, lctx: &LenCtx) -> (Geom, RefBox) {
    let mut geom = Geom::None;
    let mut rb = RefBox::Margin;
    for t in split_top(v) {
        match t.as_str() {
            "margin-box" => rb = RefBox::Margin,
            "border-box" => rb = RefBox::Border,
            "padding-box" => rb = RefBox::Padding,
            "content-box" => rb = RefBox::Content,
            _ => {
                let Some(p) = t.find('(') else { continue };
                let name = &t[..p];
                let inner = t[p + 1..].trim_end_matches(')').trim();
                match name {
                    "circle" | "ellipse" => {
                        let (a, at) = match inner.find(" at ") {
                            Some(i) => (&inner[..i], Some(&inner[i + 4..])),
                            None if inner.starts_with("at ") => ("", Some(&inner[3..])),
                            None => (inner, None),
                        };
                        let rt = split_top(a);
                        let pt = at.map(split_top).unwrap_or_default();
                        let (cx, cy) = parse_pos(&pt, lctx);
                        geom = if name == "circle" {
                            Geom::Circle { r: rt.first().map(|t| rad(t, lctx)).unwrap_or(Rad::Closest), cx, cy }
                        } else {
                            let rx = rt.first().map(|t| rad(t, lctx)).unwrap_or(Rad::Closest);
                            let ry = rt.get(1).map(|t| rad(t, lctx)).unwrap_or(rx);
                            Geom::Ellipse { rx, ry, cx, cy }
                        };
                    }
                    "inset" => {
                        let main = inner.split(" round ").next().unwrap_or(inner);
                        let l: Vec<Len> = split_top(main).iter().filter_map(|t| parse_len(t, lctx)).collect();
                        let z = Len::Px(0.0);
                        let g = |i: usize| l.get(i).copied();
                        let (t_, r_, b_, l_) = match l.len() {
                            1 => (l[0], l[0], l[0], l[0]),
                            2 => (l[0], l[1], l[0], l[1]),
                            3 => (l[0], l[1], l[2], l[1]),
                            4 => (g(0).unwrap_or(z), g(1).unwrap_or(z), g(2).unwrap_or(z), g(3).unwrap_or(z)),
                            _ => (z, z, z, z),
                        };
                        geom = Geom::Inset { t: t_, r: r_, b: b_, l: l_ };
                    }
                    "polygon" => {
                        let mut pts = vec![];
                        for (i, part) in inner.split(',').enumerate() {
                            let ws: Vec<&str> = part.split_whitespace().collect();
                            if i == 0 && (ws.first() == Some(&"nonzero") || ws.first() == Some(&"evenodd")) && ws.len() == 1 {
                                continue;
                            }
                            if ws.len() == 2 {
                                if let (Some(x), Some(y)) = (parse_len(ws[0], lctx), parse_len(ws[1], lctx)) {
                                    pts.push((x, y));
                                }
                            }
                        }
                        if pts.len() >= 3 {
                            geom = Geom::Polygon(pts);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (geom, rb)
}

/// Taffy float / clear for standards mode.
pub fn to_taffy_hook(s: &Style, t: &mut taffy::Style) {
    if !crate::layout::standards::on() {
        return;
    }
    if let Some(f) = &s.flt {
        if s.position != crate::style::Position::Absolute {
            t.float = match f.float {
                Some(Side::Left) => taffy::Float::Left,
                Some(Side::Right) => taffy::Float::Right,
                None => taffy::Float::None,
            };
        }
        t.clear = match (f.clear_left, f.clear_right) {
            (true, true) => taffy::Clear::Both,
            (true, false) => taffy::Clear::Left,
            (false, true) => taffy::Clear::Right,
            _ => taffy::Clear::None,
        };
    }
}

pub fn is_floated(s: &Style) -> bool {
    crate::layout::standards::on() && s.position != crate::style::Position::Absolute && s.flt.as_ref().is_some_and(|f| f.float.is_some())
}

// ---------------------------------------------------------------------------------------------
// Float areas
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl R {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
}

/// One float as seen from an inline formatting context (coordinates relative to the IFC box).
#[derive(Clone, Debug)]
pub struct Excl {
    pub side: Side,
    pub margin: R,
    pub refr: R,
    pub geom: Rc<(Geom, f32)>,
}

impl Excl {
    pub fn same(&self, o: &Excl) -> bool {
        let e = |a: f32, b: f32| (a - b).abs() < 0.01;
        self.side == o.side
            && e(self.margin.x0, o.margin.x0)
            && e(self.margin.y0, o.margin.y0)
            && e(self.margin.x1, o.margin.x1)
            && e(self.margin.y1, o.margin.y1)
            && e(self.refr.x0, o.refr.x0)
            && e(self.refr.y0, o.refr.y0)
            && e(self.refr.x1, o.refr.x1)
            && e(self.refr.y1, o.refr.y1)
    }

    pub fn translated(&self, dx: f32, dy: f32) -> Excl {
        let t = |r: R| R { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy };
        Excl { side: self.side, margin: t(self.margin), refr: t(self.refr), geom: self.geom.clone() }
    }

    fn rl(l: Len, basis: f32) -> f32 {
        match l {
            Len::Px(p) => p,
            Len::Pct(p) => basis * p / 100.0,
            Len::Auto => 0.0,
        }
    }

    /// Horizontal extent of the shape (without shape-margin) at height `y`.
    fn span(&self, y: f32) -> Option<(f32, f32)> {
        let r = self.refr;
        let (w, h) = (r.w(), r.h());
        match &self.geom.0 {
            Geom::None => Some((self.margin.x0, self.margin.x1)),
            Geom::Inset { t, r: rr, b, l } => {
                let (x0, x1) = (r.x0 + Self::rl(*l, w), r.x1 - Self::rl(*rr, w));
                let (y0, y1) = (r.y0 + Self::rl(*t, h), r.y1 - Self::rl(*b, h));
                (y >= y0 && y <= y1 && x1 > x0).then_some((x0, x1))
            }
            Geom::Circle { r: rd, cx, cy } => {
                let (cxp, cyp) = (r.x0 + Self::rl(*cx, w), r.y0 + Self::rl(*cy, h));
                let near = (cxp - r.x0).abs().min((r.x1 - cxp).abs()).min((cyp - r.y0).abs()).min((r.y1 - cyp).abs());
                let far = (cxp - r.x0).abs().max((r.x1 - cxp).abs()).max((cyp - r.y0).abs()).max((r.y1 - cyp).abs());
                let rr = match rd {
                    Rad::Len(Len::Pct(p)) => ((w * w + h * h) / 2.0).sqrt() * p / 100.0,
                    Rad::Len(l) => Self::rl(*l, w),
                    Rad::Closest => near,
                    Rad::Farthest => far,
                };
                let dy = y - cyp;
                (dy.abs() <= rr).then(|| {
                    let hw = (rr * rr - dy * dy).max(0.0).sqrt();
                    (cxp - hw, cxp + hw)
                })
            }
            Geom::Ellipse { rx, ry, cx, cy } => {
                let (cxp, cyp) = (r.x0 + Self::rl(*cx, w), r.y0 + Self::rl(*cy, h));
                let f = |rd: &Rad, basis: f32, c: f32, lo: f32, hi: f32| match rd {
                    Rad::Len(l) => Self::rl(*l, basis),
                    Rad::Closest => (c - lo).abs().min((hi - c).abs()),
                    Rad::Farthest => (c - lo).abs().max((hi - c).abs()),
                };
                let (rxp, ryp) = (f(rx, w, cxp, r.x0, r.x1), f(ry, h, cyp, r.y0, r.y1));
                if ryp <= 0.0 || rxp <= 0.0 {
                    return None;
                }
                let t = (y - cyp) / ryp;
                (t.abs() <= 1.0).then(|| {
                    let hw = rxp * (1.0 - t * t).max(0.0).sqrt();
                    (cxp - hw, cxp + hw)
                })
            }
            Geom::Polygon(pts) => {
                let p: Vec<(f32, f32)> = pts.iter().map(|(x, yy)| (r.x0 + Self::rl(*x, w), r.y0 + Self::rl(*yy, h))).collect();
                let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    if (a.1 - b.1).abs() < 1e-6 {
                        if (y - a.1).abs() < 0.01 {
                            lo = lo.min(a.0.min(b.0));
                            hi = hi.max(a.0.max(b.0));
                        }
                        continue;
                    }
                    let (ya, yb) = (a.1.min(b.1), a.1.max(b.1));
                    if y >= ya && y <= yb {
                        let t = (y - a.1) / (b.1 - a.1);
                        let x = a.0 + t * (b.0 - a.0);
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
                (lo <= hi).then_some((lo, hi))
            }
        }
    }

    /// Does the float's margin box overlap the band [ya, yb)?
    pub fn overlaps(&self, ya: f32, yb: f32) -> bool {
        self.margin.y1 > ya + 0.001 && self.margin.y0 < yb - 0.001 && self.margin.w() > 0.0
    }

    /// For a left float the x of its right edge within the band, for a right float the x of its left edge.
    pub fn edge(&self, ya: f32, yb: f32) -> Option<f32> {
        if !self.overlaps(ya, yb) {
            return None;
        }
        if matches!(self.geom.0, Geom::None) && self.refr == self.margin {
            return Some(if self.side == Side::Left { self.margin.x1 } else { self.margin.x0 });
        }
        let m = self.geom.1;
        let n = 6;
        let mut best: Option<f32> = None;
        for k in 0..=n {
            let y = (ya + (yb - ya) * k as f32 / n as f32).clamp(self.margin.y0, self.margin.y1 - 0.01);
            // shape-margin: look m above and below, and extend sideways by m
            let mut sp: Option<(f32, f32)> = None;
            let steps = if m > 0.0 { 4 } else { 0 };
            for j in -steps..=steps {
                let yy = y + m * j as f32 / steps.max(1) as f32;
                if let Some((a, b)) = self.span(yy) {
                    let grow = if m > 0.0 { m * (1.0 - (j as f32 / steps as f32).powi(2)).max(0.0).sqrt() } else { 0.0 };
                    let (a, b) = (a - grow, b + grow);
                    sp = Some(match sp {
                        Some((lo, hi)) => (lo.min(a), hi.max(b)),
                        None => (a, b),
                    });
                }
            }
            let Some((a, b)) = sp else { continue };
            let e = if self.side == Side::Left { b.min(self.margin.x1) } else { a.max(self.margin.x0) };
            best = Some(match best {
                Some(v) => {
                    if self.side == Side::Left {
                        v.max(e)
                    } else {
                        v.min(e)
                    }
                }
                None => e,
            });
        }
        best
    }
}

/// Free interval [left, right] of the band [ya, yb) in a line box `width` wide.
pub fn free_span(ex: &[Excl], ya: f32, yb: f32, width: f32) -> (f32, f32) {
    let (mut l, mut r) = (0.0f32, width);
    for e in ex {
        if let Some(x) = e.edge(ya, yb) {
            if e.side == Side::Left {
                l = l.max(x);
            } else {
                r = r.min(x);
            }
        }
    }
    (l, r)
}

// ---------------------------------------------------------------------------------------------
// Line breaking with a different slot per line
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct LineSlot {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub w: f32,
    pub y: f32,
}

fn chunk_w(atoms: &[Atom], start: usize) -> f32 {
    let mut w = 0.0;
    for (k, a) in atoms[start..].iter().enumerate() {
        if a.kind == AtomKind::Br {
            break;
        }
        w += a.w;
        if a.brk {
            break;
        }
        if k + start + 1 < atoms.len() {
            w += a.sp;
        }
    }
    w
}

/// Like `inline::break_lines` but every line has its own x offset, width and top. `slot(y, need)` returns
/// (x, w, y) of the first place at or below `y` where `need` px (the first unbreakable chunk) fit.
pub fn break_lines_slots(atoms: &[Atom], slot: &mut dyn FnMut(f32, f32) -> (f32, f32, f32), est: &dyn Fn(&[Atom]) -> f32) -> Vec<LineSlot> {
    let solid = |a: &Atom| a.w > 0.0 || matches!(a.kind, AtomKind::Atomic(_));
    let ends = |i: usize| matches!(atoms.get(i).map(|a| a.kind), Some(AtomKind::End(_)));
    let mut lines: Vec<LineSlot> = vec![];
    let mut start = 0usize;
    let (mut has_content, mut may_break) = (false, false);
    let (mut sx, mut sw, mut sy) = slot(0.0, chunk_w(atoms, 0));
    let mut x = 0.0f32;
    let mut last_brk: Option<usize> = None;
    let mut i = 0;
    macro_rules! push {
        ($end:expr) => {{
            let end = $end;
            lines.push(LineSlot { start, end, x: sx, w: sw, y: sy });
            let ny = sy + est(&atoms[start..end]);
            start = end;
            let r = slot(ny, chunk_w(atoms, start.min(atoms.len())));
            sx = r.0;
            sw = r.1;
            sy = r.2;
        }};
    }
    while i < atoms.len() {
        let a = atoms[i];
        if a.kind == AtomKind::Br {
            i += 1;
            while ends(i) {
                i += 1;
            }
            push!(i);
            (x, has_content, last_brk, may_break) = (0.0, false, None, false);
            continue;
        }
        let lead = !has_content && a.w == 0.0 && matches!(a.kind, AtomKind::Text { .. });
        if has_content && x + a.w > sw + 0.01 {
            if let Some(b) = last_brk {
                push!(b);
                x = atoms[b..i].iter().map(|p| p.w + p.sp).sum();
                has_content = atoms[b..i].iter().any(solid);
                last_brk = None;
                continue;
            }
        }
        if !ends(i) {
            may_break = a.brk;
        }
        x += a.w + if lead { 0.0 } else { a.sp };
        has_content |= solid(&a);
        i += 1;
        if may_break && !ends(i) {
            last_brk = Some(i);
        }
    }
    if start < atoms.len() || lines.is_empty() {
        lines.push(LineSlot { start, end: atoms.len(), x: sx, w: sw, y: sy });
    }
    lines
}

pub fn align_off(align: crate::style::TextAlign, w: f32, line_w: f32) -> f32 {
    use crate::style::TextAlign;
    match align {
        TextAlign::Center if line_w < w => (w - line_w) / 2.0,
        TextAlign::Right if line_w < w => w - line_w,
        _ => 0.0,
    }
}
