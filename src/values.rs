//! values: math functions (calc/min/max/clamp/...), extra units, `env()`, shorthand expansion,
//! CSS-wide keywords (inherit/initial/unset/revert, `all`) and the content-box estimates used for
//! percentages inside `calc()` and for `@container` queries.

use crate::css::{Len, LenCtx};
use crate::html::{Dom, NodeId};
use crate::style::Style;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

// ---------------------------------------------------------------------------------------------
// Box estimates (containing block approximation, filled while the cascade walks the tree)
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Boxes {
    boxes: Vec<(f32, f32)>,
    containers: HashMap<NodeId, Vec<String>>,
    any_container: bool,
}

thread_local! {
    static BOXES: RefCell<Boxes> = RefCell::new(Boxes::default());
}

pub fn reset(n: usize, vw: f32, vh: f32) {
    BOXES.with(|b| {
        let mut b = b.borrow_mut();
        b.boxes.clear();
        b.boxes.resize(n, (vw, vh));
        b.containers.clear();
        b.any_container = false;
    });
}

/// Estimated content box of the containing block for element `id`.
pub fn containing_box(dom: &Dom, id: NodeId) -> (f32, f32) {
    let p = dom.nodes[id].parent.unwrap_or(0);
    BOXES.with(|b| b.borrow().boxes.get(p).copied().unwrap_or((1200.0, 630.0)))
}

/// Records the estimated content box of `id` (called once its style is computed).
pub fn record(dom: &Dom, id: NodeId, s: &Style) {
    let bx = containing_box(dom, id);
    let res = |l: Len, basis: f32| match l {
        Len::Px(p) => Some(p),
        Len::Pct(p) => Some(basis * p / 100.0),
        Len::Auto => None,
    };
    let r = |l: Len| res(l, bx.0).unwrap_or(0.0);
    let pad_w = r(s.padding[1]) + r(s.padding[3]) + s.border_width[1] + s.border_width[3];
    let pad_h = r(s.padding[0]) + r(s.padding[2]) + s.border_width[0] + s.border_width[2];
    let mut w = match res(s.width, bx.0) {
        Some(w) => {
            if s.border_box {
                w - pad_w
            } else {
                w
            }
        }
        None => bx.0 - r(s.margin[1]) - r(s.margin[3]) - pad_w,
    };
    if let Some(m) = res(s.max_width, bx.0) {
        w = w.min(if s.border_box { m - pad_w } else { m });
    }
    let h = match res(s.height, bx.1) {
        Some(h) => {
            if s.border_box {
                h - pad_h
            } else {
                h
            }
        }
        None => bx.1,
    };
    BOXES.with(|b| {
        if let Some(slot) = b.borrow_mut().boxes.get_mut(id) {
            *slot = (w.max(0.0), h.max(0.0));
        }
    });
}

/// Notes `container-type` / `container-name` / `container` declarations of an element.
pub fn note_container(id: NodeId, decls: &[(String, String)]) {
    let mut is = false;
    let mut names: Vec<String> = vec![];
    let mut seen = false;
    for (n, v) in decls {
        let lv = v.to_ascii_lowercase();
        match n.as_str() {
            "container-type" => {
                seen = true;
                is = lv.trim() != "normal";
            }
            "container-name" => {
                seen = true;
                names = lv.split_whitespace().filter(|x| *x != "none").map(String::from).collect();
            }
            "container" => {
                seen = true;
                let (nm, ty) = match lv.split_once('/') {
                    Some((a, b)) => (a, b.trim()),
                    None => (lv.as_str(), ""),
                };
                names = nm.split_whitespace().filter(|x| *x != "none").map(String::from).collect();
                is = ty != "normal";
            }
            _ => {}
        }
    }
    if seen && is {
        BOXES.with(|b| {
            let mut b = b.borrow_mut();
            b.containers.insert(id, names);
            b.any_container = true;
        });
    }
}

/// Content box of the nearest ancestor container (optionally named).
pub fn container_box(dom: &Dom, id: NodeId, name: Option<&str>) -> Option<(f32, f32)> {
    BOXES.with(|b| {
        let b = b.borrow();
        if !b.any_container {
            return None;
        }
        let mut cur = dom.nodes[id].parent;
        while let Some(p) = cur {
            if let Some(names) = b.containers.get(&p) {
                if name.is_none_or(|n| names.iter().any(|x| x == n)) {
                    return b.boxes.get(p).copied();
                }
            }
            cur = dom.nodes[p].parent;
        }
        None
    })
}

// ---------------------------------------------------------------------------------------------
// Math expressions
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum K {
    Num,
    Len,
    Ang,
}

#[derive(Clone, Copy)]
struct V {
    px: f32,
    pct: f32,
    k: K,
}

impl V {
    fn num(n: f32) -> V {
        V { px: n, pct: 0.0, k: K::Num }
    }
    fn at(&self, basis: f32) -> f32 {
        self.px + self.pct * basis / 100.0
    }
}

struct Ev<'a> {
    c: Vec<char>,
    i: usize,
    ctx: &'a LenCtx,
    basis: f32,
}

const MATH_FNS: &[&str] = &[
    "calc", "-webkit-calc", "-moz-calc", "min", "max", "clamp", "abs", "sign", "sqrt", "pow", "hypot", "sin", "cos", "tan", "mod",
    "rem", "round", "env",
];

fn unit_px(unit: &str, ctx: &LenCtx) -> Option<f32> {
    let fs = ctx.font_size;
    Some(match unit {
        "px" => 1.0,
        "em" => fs,
        "rem" => ctx.root_font_size,
        "vw" | "svw" | "lvw" | "dvw" => ctx.vw / 100.0,
        "vh" | "svh" | "lvh" | "dvh" => ctx.vh / 100.0,
        "vmin" | "svmin" | "lvmin" | "dvmin" => ctx.vw.min(ctx.vh) / 100.0,
        "vmax" | "svmax" | "lvmax" | "dvmax" => ctx.vw.max(ctx.vh) / 100.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "in" => 96.0,
        "q" => 96.0 / 101.6,
        "ch" => fs * 0.6,
        "ex" => fs * 0.53,
        "cap" => fs * 0.73,
        "ic" => fs,
        "lh" => fs * 1.21,
        "rlh" => ctx.root_font_size * 1.21,
        _ => return None,
    })
}

fn fmt(v: f32) -> String {
    let r = (v * 10000.0).round() / 10000.0;
    format!("{}", r)
}

impl<'a> Ev<'a> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn expr(&mut self) -> Option<V> {
        let mut a = self.term()?;
        loop {
            self.ws();
            match self.peek() {
                Some('+') => {
                    self.i += 1;
                    let b = self.term()?;
                    a = add(a, b, 1.0)?;
                }
                Some('-') => {
                    self.i += 1;
                    let b = self.term()?;
                    a = add(a, b, -1.0)?;
                }
                _ => return Some(a),
            }
        }
    }
    fn term(&mut self) -> Option<V> {
        let mut a = self.factor()?;
        loop {
            self.ws();
            match self.peek() {
                Some('*') => {
                    self.i += 1;
                    let b = self.factor()?;
                    a = if a.k == K::Num {
                        V { px: b.px * a.px, pct: b.pct * a.px, k: b.k }
                    } else if b.k == K::Num {
                        V { px: a.px * b.px, pct: a.pct * b.px, k: a.k }
                    } else {
                        return None;
                    };
                }
                Some('/') => {
                    self.i += 1;
                    let b = self.factor()?;
                    if b.k != K::Num || b.px == 0.0 {
                        return None;
                    }
                    a = V { px: a.px / b.px, pct: a.pct / b.px, k: a.k };
                }
                _ => return Some(a),
            }
        }
    }
    fn args(&mut self) -> Option<Vec<V>> {
        // after '('
        let mut out = vec![];
        loop {
            self.ws();
            if self.peek() == Some(')') {
                self.i += 1;
                return Some(out);
            }
            out.push(self.expr()?);
            self.ws();
            match self.peek() {
                Some(',') => self.i += 1,
                Some(')') => {}
                _ => return None,
            }
        }
    }
    fn factor(&mut self) -> Option<V> {
        self.ws();
        let c = self.peek()?;
        if c == '(' {
            self.i += 1;
            let v = self.expr()?;
            self.ws();
            if self.peek() != Some(')') {
                return None;
            }
            self.i += 1;
            return Some(v);
        }
        if c == '+' || c == '-' {
            if c == '-' && self.c.get(self.i + 1).is_some_and(|n| n.is_ascii_alphabetic()) {
                return self.func();
            }
            self.i += 1;
            let v = self.factor()?;
            return Some(if c == '-' { V { px: -v.px, pct: -v.pct, k: v.k } } else { v });
        }
        if c.is_ascii_digit() || c == '.' {
            return self.number();
        }
        self.func()
    }
    fn number(&mut self) -> Option<V> {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.peek().is_some_and(|c| c == 'e' || c == 'E') {
            let n1 = self.c.get(self.i + 1).copied();
            let n2 = self.c.get(self.i + 2).copied();
            let ok = n1.is_some_and(|c| c.is_ascii_digit()) || (matches!(n1, Some('+' | '-')) && n2.is_some_and(|c| c.is_ascii_digit()));
            if ok {
                self.i += 2;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
        }
        let n: f32 = self.c[st..self.i].iter().collect::<String>().parse().ok()?;
        if self.peek() == Some('%') {
            self.i += 1;
            return Some(V { px: 0.0, pct: n, k: K::Len });
        }
        let us = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let unit: String = self.c[us..self.i].iter().collect::<String>().to_ascii_lowercase();
        Some(match unit.as_str() {
            "" => V::num(n),
            "deg" => V { px: n, pct: 0.0, k: K::Ang },
            "rad" => V { px: n.to_degrees(), pct: 0.0, k: K::Ang },
            "turn" => V { px: n * 360.0, pct: 0.0, k: K::Ang },
            "grad" => V { px: n * 0.9, pct: 0.0, k: K::Ang },
            u => V { px: n * unit_px(u, self.ctx)?, pct: 0.0, k: K::Len },
        })
    }
    fn func(&mut self) -> Option<V> {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            self.i += 1;
        }
        let name: String = self.c[st..self.i].iter().collect::<String>().to_ascii_lowercase();
        if self.peek() != Some('(') {
            return match name.as_str() {
                "pi" => Some(V::num(std::f32::consts::PI)),
                "e" => Some(V::num(std::f32::consts::E)),
                "infinity" => Some(V::num(f32::MAX / 4.0)),
                _ => None,
            };
        }
        self.i += 1;
        if name == "env" {
            // env(name, fallback) -> fallback or 0
            let mut depth = 1;
            let st = self.i;
            while let Some(c) = self.peek() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                self.i += 1;
            }
            let inner: String = self.c[st..self.i].iter().collect();
            self.i += 1;
            if inner.trim().to_ascii_lowercase().starts_with("safe-area-inset-") {
                return Some(V { px: 0.0, pct: 0.0, k: K::Len });
            }
            return match inner.split_once(',') {
                Some((_, f)) => {
                    let mut e = Ev { c: f.chars().collect(), i: 0, ctx: self.ctx, basis: self.basis };
                    e.expr()
                }
                None => Some(V { px: 0.0, pct: 0.0, k: K::Len }),
            };
        }
        if name == "round" {
            // round([strategy,] value, step)
            self.ws();
            let save = self.i;
            let mut strategy = "nearest".to_string();
            while self.peek().is_some_and(|c| c.is_ascii_alphabetic() || c == '-') {
                self.i += 1;
            }
            let word: String = self.c[save..self.i].iter().collect();
            if matches!(word.as_str(), "nearest" | "up" | "down" | "to-zero") {
                strategy = word;
                self.ws();
                if self.peek() == Some(',') {
                    self.i += 1;
                }
            } else {
                self.i = save;
            }
            let a = self.args()?;
            let (v, step) = (*a.first()?, a.get(1).copied().unwrap_or(V::num(1.0)));
            let (x, st) = (v.at(self.basis), step.at(self.basis));
            if st == 0.0 {
                return None;
            }
            let q = x / st;
            let q = match strategy.as_str() {
                "up" => q.ceil(),
                "down" => q.floor(),
                "to-zero" => q.trunc(),
                _ => q.round(),
            };
            return Some(V { px: q * st, pct: 0.0, k: v.k });
        }
        let a = self.args()?;
        let b = self.basis;
        let first = *a.first()?;
        match name.as_str() {
            "calc" | "-webkit-calc" | "-moz-calc" => (a.len() == 1).then_some(first),
            "min" | "max" => {
                let mut best = first;
                for v in &a[1..] {
                    if v.k != best.k {
                        return None;
                    }
                    let less = v.at(b) < best.at(b);
                    if less == (name == "min") && v.at(b) != best.at(b) {
                        best = *v;
                    }
                }
                Some(best)
            }
            "clamp" => {
                if a.len() != 3 {
                    return None;
                }
                let (lo, v, hi) = (a[0], a[1], a[2]);
                let m = if v.at(b) < hi.at(b) { v } else { hi };
                Some(if m.at(b) > lo.at(b) { m } else { lo })
            }
            "abs" => {
                let neg = first.at(b) < 0.0;
                Some(if neg { V { px: -first.px, pct: -first.pct, k: first.k } } else { first })
            }
            "sign" => Some(V::num(if first.at(b) > 0.0 { 1.0 } else if first.at(b) < 0.0 { -1.0 } else { 0.0 })),
            "sqrt" => Some(V::num(first.px.sqrt())),
            "pow" => Some(V::num(first.px.powf(a.get(1)?.px))),
            "hypot" => Some(V { px: a.iter().map(|v| v.at(b) * v.at(b)).sum::<f32>().sqrt(), pct: 0.0, k: first.k }),
            "sin" | "cos" | "tan" => {
                let r = if first.k == K::Ang { first.px.to_radians() } else { first.px };
                Some(V::num(match name.as_str() {
                    "sin" => r.sin(),
                    "cos" => r.cos(),
                    _ => r.tan(),
                }))
            }
            "mod" | "rem" => {
                let (x, y) = (first.at(b), a.get(1)?.at(b));
                if y == 0.0 {
                    return None;
                }
                let r = if name == "mod" { x - y * (x / y).floor() } else { x % y };
                Some(V { px: r, pct: 0.0, k: first.k })
            }
            _ => None,
        }
    }
}

fn add(a: V, b: V, sign: f32) -> Option<V> {
    if a.k != b.k {
        return None;
    }
    Some(V { px: a.px + sign * b.px, pct: a.pct + sign * b.pct, k: a.k })
}

fn render(v: V, basis: f32) -> String {
    match v.k {
        K::Num => fmt(v.px),
        K::Ang => format!("{}deg", fmt(v.px)),
        K::Len => {
            if v.pct == 0.0 {
                format!("{}px", fmt(v.px))
            } else if v.px == 0.0 {
                format!("{}%", fmt(v.pct))
            } else {
                format!("{}px", fmt(v.at(basis)))
            }
        }
    }
}

fn is_id(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80
}

fn needs_rewrite(v: &str) -> bool {
    for f in ["calc(", "min(", "max(", "clamp(", "env(", "abs(", "sign(", "sqrt(", "pow(", "hypot(", "sin(", "cos(", "tan(", "mod(", "rem(", "round("] {
        if v.contains(f) {
            return true;
        }
    }
    let b = v.as_bytes();
    for i in 1..b.len() {
        if (b[i - 1].is_ascii_digit() || b[i - 1] == b'.') && matches!(b[i], b'c' | b'e' | b'l' | b'r' | b's' | b'd' | b'i') {
            let rest = &v[i..];
            for u in ["ch", "ex", "lh", "rlh", "cap", "ic", "sv", "lv", "dv"] {
                if rest.starts_with(u) {
                    return true;
                }
            }
        }
    }
    false
}

/// Rewrites math functions, `env()` and the extra units in `v` to plain `px` / `%` / number values.
pub fn math<'a>(name: &str, v: &'a str, ctx: &LenCtx, bx: (f32, f32)) -> Cow<'a, str> {
    if !needs_rewrite(v) {
        return Cow::Borrowed(v);
    }
    let basis = match name {
        "height" | "min-height" | "max-height" | "top" | "bottom" | "inset-block" | "block-size" => bx.1,
        "font-size" | "line-height" => ctx.font_size,
        _ => bx.0,
    };
    let b = v.as_bytes();
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    let mut changed = false;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c {
                j += 1;
            }
            let j = (j + 1).min(b.len());
            out.push_str(&v[i..j]);
            i = j;
            continue;
        }
        if c == b'#' {
            let mut j = i + 1;
            while j < b.len() && is_id(b[j]) {
                j += 1;
            }
            out.push_str(&v[i..j]);
            i = j;
            continue;
        }
        let prev_id = i > 0 && is_id(b[i - 1]);
        if !prev_id && (c.is_ascii_alphabetic() || c == b'-' || c == b'_') {
            let mut j = i;
            while j < b.len() && is_id(b[j]) {
                j += 1;
            }
            let ident = v[i..j].to_ascii_lowercase();
            if j < b.len() && b[j] == b'(' {
                let mut depth = 0;
                let mut k = j;
                let mut end = None;
                while k < b.len() {
                    match b[k] {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                end = Some(k);
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                if let Some(end) = end {
                    if ident == "url" {
                        out.push_str(&v[i..=end]);
                        i = end + 1;
                        continue;
                    }
                    if MATH_FNS.contains(&ident.as_str()) {
                        let mut e = Ev { c: v[i..=end].chars().collect(), i: 0, ctx, basis };
                        if let Some(r) = e.expr() {
                            if e.i >= e.c.len() {
                                out.push_str(&render(r, basis));
                                changed = true;
                                i = end + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            out.push_str(&v[i..j]);
            i = j;
            continue;
        }
        if !prev_id && (c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
                j += 1;
            }
            let ns = &v[i..j];
            let us = j;
            while j < b.len() && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            let unit = v[us..j].to_ascii_lowercase();
            if matches!(unit.as_str(), "ch" | "ex" | "lh" | "rlh" | "cap" | "ic") || (unit.len() >= 3 && matches!(&unit[..2], "sv" | "lv" | "dv")) {
                if let (Ok(n), Some(k)) = (ns.parse::<f32>(), unit_px(&unit, ctx)) {
                    out.push_str(&format!("{}px", fmt(n * k)));
                    changed = true;
                    i = j;
                    continue;
                }
            }
            out.push_str(&v[i..j]);
            i = j;
            continue;
        }
        let ch = v[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    if changed { Cow::Owned(out) } else { Cow::Borrowed(v) }
}

// ---------------------------------------------------------------------------------------------
// Shorthands
// ---------------------------------------------------------------------------------------------

fn two(v: &str) -> (String, String) {
    let t = crate::css::split_top(v, ' ');
    let a = t.first().copied().unwrap_or("").to_string();
    let b = t.get(1).copied().unwrap_or(&a).to_string();
    (a, b)
}

fn font_shorthand(v: &str, out: &mut Vec<(String, String)>) {
    let v = v.replace(" / ", "/").replace("/ ", "/").replace(" /", "/");
    let toks = crate::css::split_top(&v, ' ');
    let (mut style, mut weight) = ("normal".to_string(), "400".to_string());
    let mut i = 0;
    let is_size = |t: &str| {
        let head = t.split('/').next().unwrap_or("");
        matches!(head, "xx-small" | "x-small" | "small" | "medium" | "large" | "x-large" | "xx-large" | "larger" | "smaller")
            || head.ends_with('%')
            || head.starts_with("calc(")
            || head.starts_with("clamp(")
            || head.starts_with("min(")
            || head.starts_with("max(")
            || (head.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '.') && head.chars().any(|c| c.is_ascii_alphabetic()))
    };
    while i < toks.len() {
        let t = toks[i].to_ascii_lowercase();
        if is_size(&t) {
            break;
        }
        match t.as_str() {
            "italic" | "oblique" => style = "italic".into(),
            "bold" | "bolder" | "lighter" => weight = t.clone(),
            n if n.parse::<f32>().is_ok() => weight = n.into(),
            _ => {}
        }
        i += 1;
    }
    if i >= toks.len() {
        return;
    }
    let (size, lh) = match toks[i].split_once('/') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (toks[i].to_string(), "normal".to_string()),
    };
    let family = toks[i + 1..].join(" ");
    if family.is_empty() {
        return;
    }
    out.push(("font-style".into(), style));
    out.push(("font-weight".into(), weight));
    out.push(("font-size".into(), size));
    out.push(("line-height".into(), lh));
    out.push(("font-family".into(), family));
}

/// Expands shorthands/logical properties Sumi's `apply` does not know into longhands it does, and
/// rewrites `font-size` CSS-wide keywords. Returns the list unchanged when nothing applies.
pub fn normalize(list: Vec<(String, String)>, parent: &Style) -> Vec<(String, String)> {
    let needs = list.iter().any(|(n, _)| {
        matches!(n.as_str(), "font" | "place-items" | "place-content" | "place-self" | "inline-size" | "block-size")
            || n.contains("-inline")
            || n.contains("-block")
            || n == "font-size"
    });
    if !needs {
        return list;
    }
    let mut out = Vec::with_capacity(list.len() + 4);
    for (n, v) in list {
        let lv = v.trim().to_ascii_lowercase();
        let kw = matches!(lv.as_str(), "inherit" | "initial" | "unset" | "revert" | "revert-layer");
        if n == "font-size" {
            if kw {
                match lv.as_str() {
                    "inherit" | "unset" => out.push((n, format!("{}px", parent.font_size))),
                    "initial" | "revert" => out.push((n, "16px".into())),
                    _ => {}
                }
            } else {
                out.push((n, v));
            }
            continue;
        }
        if kw && n == "font" {
            for p in ["font-style", "font-weight", "font-size", "line-height", "font-family"] {
                if p == "font-size" {
                    let s = if matches!(lv.as_str(), "inherit" | "unset") { format!("{}px", parent.font_size) } else { "16px".into() };
                    out.push((p.into(), s));
                } else {
                    out.push((p.into(), v.clone()));
                }
            }
            continue;
        }
        let mut push = |a: &str, b: String| out.push((a.to_string(), b));
        match n.as_str() {
            "font" => {
                let mut tmp = vec![];
                font_shorthand(&v, &mut tmp);
                out.extend(tmp);
            }
            "place-items" => {
                let (a, b) = two(&v);
                push("align-items", a);
                push("justify-items", b); // grid: the inline half matters for grid containers
            }
            "place-self" => {
                let (a, b) = two(&v);
                push("align-self", a);
                push("justify-self", b); // grid:
            }
            "place-content" => {
                let (a, b) = two(&v);
                push("align-content", a);
                push("justify-content", b);
            }
            "inline-size" => push("width", v),
            "block-size" => push("height", v),
            "min-inline-size" => push("min-width", v),
            "min-block-size" => push("min-height", v),
            "max-inline-size" => push("max-width", v),
            "max-block-size" => push("max-height", v),
            "margin-inline" | "padding-inline" | "inset-inline" | "margin-block" | "padding-block" | "inset-block" => {
                let (base, axis) = n.split_once('-').unwrap();
                let (a, b) = two(&v);
                let (s, e) = if axis == "inline" { ("left", "right") } else { ("top", "bottom") };
                let name = |side: &str| if base == "inset" { side.to_string() } else { format!("{}-{}", base, side) };
                push(&name(s), a);
                push(&name(e), b);
            }
            _ => {
                let mapped = [("-inline-start", "left"), ("-inline-end", "right"), ("-block-start", "top"), ("-block-end", "bottom")]
                    .iter()
                    .find_map(|(from, to)| {
                        n.strip_suffix(from)
                            .filter(|b| matches!(*b, "margin" | "padding" | "inset"))
                            .map(|b| if b == "inset" { to.to_string() } else { format!("{}-{}", b, to) })
                    });
                match mapped {
                    Some(m) => push(&m, v),
                    None => out.push((n, v)),
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// CSS-wide keywords and `all`
// ---------------------------------------------------------------------------------------------

pub fn is_keyword(v: &str) -> Option<&'static str> {
    let t = v.trim();
    ["inherit", "initial", "unset", "revert-layer", "revert"].into_iter().find(|k| t.eq_ignore_ascii_case(k))
}

const INHERITED: &[&str] = &[
    "color", "font-family", "font-weight", "font-style", "line-height", "letter-spacing", "text-align", "text-transform", "white-space",
    "word-break", "overflow-wrap", "word-wrap", "text-shadow", "visibility",
];

/// Properties covered by `all`.
const PROPS: &[&str] = &[
    "color", "font-family", "font-weight", "font-style", "line-height", "letter-spacing", "text-align", "text-transform", "text-decoration",
    "white-space", "word-break", "overflow-wrap", "text-shadow", "visibility", "display", "vertical-align", "position", "top", "right", "bottom", "left",
    "width", "height", "min-width", "min-height", "max-width", "max-height", "aspect-ratio", "margin", "padding", "border-width",
    "border-color", "border-style", "border-radius", "box-sizing", "overflow", "flex-direction", "flex-wrap", "justify-content",
    "align-items", "align-self", "align-content", "gap", "flex-grow", "flex-shrink", "flex-basis", "order", "z-index", "opacity",
    "background-color", "background-image", "background-size", "background-position", "background-repeat", "box-shadow", "transform",
    "transform-origin", "object-fit", "object-position", "line-clamp", "text-overflow",
];

fn copy_prop(s: &mut Style, src: &Style, name: &str) -> bool {
    macro_rules! cp {
        ($($f:ident),+) => {{ $( s.$f = src.$f.clone(); )+ }};
    }
    match name {
        "color" => cp!(color),
        "font-family" => cp!(font_family),
        "font-weight" => cp!(font_weight),
        "font-style" => cp!(italic),
        "line-height" => cp!(line_height),
        "letter-spacing" => cp!(letter_spacing),
        "text-align" => cp!(text_align),
        "text-transform" => cp!(text_transform),
        "text-decoration" | "text-decoration-line" => cp!(text_deco),
        "white-space" => cp!(white_space),
        "word-break" => cp!(word_break),
        "overflow-wrap" | "word-wrap" => cp!(overflow_wrap_break),
        "text-shadow" => cp!(text_shadow),
        "visibility" => cp!(visible),
        "display" => cp!(display, inline_level),
        "vertical-align" => cp!(valign),
        "position" => cp!(position),
        "top" => s.inset[0] = src.inset[0],
        "right" => s.inset[1] = src.inset[1],
        "bottom" => s.inset[2] = src.inset[2],
        "left" => s.inset[3] = src.inset[3],
        "inset" => cp!(inset),
        "width" => cp!(width),
        "height" => cp!(height),
        "min-width" => cp!(min_width),
        "min-height" => cp!(min_height),
        "max-width" => cp!(max_width),
        "max-height" => cp!(max_height),
        "aspect-ratio" => cp!(aspect_ratio),
        "margin" => cp!(margin),
        "padding" => cp!(padding),
        "margin-top" => s.margin[0] = src.margin[0],
        "margin-right" => s.margin[1] = src.margin[1],
        "margin-bottom" => s.margin[2] = src.margin[2],
        "margin-left" => s.margin[3] = src.margin[3],
        "padding-top" => s.padding[0] = src.padding[0],
        "padding-right" => s.padding[1] = src.padding[1],
        "padding-bottom" => s.padding[2] = src.padding[2],
        "padding-left" => s.padding[3] = src.padding[3],
        "border" => cp!(border_width, border_color, border_style),
        "border-width" => cp!(border_width),
        "border-color" => cp!(border_color),
        "border-style" => cp!(border_style),
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let i = ["border-top", "border-right", "border-bottom", "border-left"].iter().position(|n| *n == name).unwrap();
            s.border_width[i] = src.border_width[i];
            s.border_color[i] = src.border_color[i];
            s.border_style[i] = src.border_style[i];
        }
        "border-radius" => cp!(radius),
        "box-sizing" => cp!(border_box),
        "overflow" | "overflow-x" | "overflow-y" => cp!(overflow_hidden),
        "flex-direction" => cp!(flex_direction),
        "flex-wrap" => cp!(flex_wrap),
        "flex-flow" => cp!(flex_direction, flex_wrap),
        "justify-content" => cp!(justify_content),
        "align-items" => cp!(align_items),
        "align-self" => cp!(align_self),
        "align-content" => cp!(align_content),
        "gap" | "row-gap" | "column-gap" => cp!(gap),
        "flex-grow" => cp!(flex_grow),
        "flex-shrink" => cp!(flex_shrink),
        "flex-basis" => cp!(flex_basis),
        "flex" => cp!(flex_grow, flex_shrink, flex_basis),
        "order" => cp!(order),
        "z-index" => cp!(z_index),
        "opacity" => cp!(opacity),
        "background-color" => cp!(background_color),
        "background-image" | "background-size" | "background-position" | "background-repeat" => cp!(bg_images, bg_sizes, bg_positions, bg_repeats),
        "background" => cp!(background_color, bg_images, bg_sizes, bg_positions, bg_repeats),
        "box-shadow" => cp!(box_shadow),
        "transform" => cp!(transform),
        "transform-origin" => cp!(transform_origin),
        "object-fit" => cp!(object_fit),
        "object-position" => cp!(object_position),
        "line-clamp" | "-webkit-line-clamp" => cp!(line_clamp),
        "text-overflow" => cp!(text_ellipsis),
        _ => return false,
    }
    true
}

fn apply_kw(s: &mut Style, parent: &Style, name: &str, kw: &str) -> bool {
    let default = Style::default();
    let src = match kw {
        "inherit" => parent,
        "unset" if INHERITED.contains(&name) => parent,
        _ => &default, // initial, unset on non-inherited, revert (approximated as initial)
    };
    copy_prop(s, src, name)
}

/// Handles a declaration whose value is a CSS-wide keyword, and the `all` property.
/// Returns true when the declaration was consumed.
pub fn keyword(s: &mut Style, parent: &Style, name: &str, v: &str) -> bool {
    let Some(kw) = is_keyword(v) else { return false };
    if kw == "revert-layer" {
        return true;
    }
    if name == "all" {
        for p in PROPS {
            apply_kw(s, parent, p, kw);
        }
        return true;
    }
    apply_kw(s, parent, name, kw)
}
