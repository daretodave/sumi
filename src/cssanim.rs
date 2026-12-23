//! cssanim: CSS animations sampled at a point in time (cargo feature `css-animation`).
//!
//! Sumi renders one static frame, so animations are *sampled*: `@keyframes` rules are collected while the
//! stylesheet is parsed, and while a style is cascaded the animated values for the chosen time are produced as
//! plain CSS text and appended to the element's declarations (so they flow through the normal property
//! parsers). Without a time (`Options::time == None`) nothing is applied and elements show their base styles.
//!
//! `transition` is parsed (it is accepted by `@supports` and ignored by the cascade): a static render has no
//! state change, so no transition can ever be in flight.

use crate::css::{parse_color, parse_declarations, split_function, split_top, LenCtx, Rgba};
use crate::style::Style;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

// ---------------------------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Keyframe {
    offset: f32,
    decls: Vec<(String, String)>,
    timing: Option<Timing>,
}

thread_local! {
    static KF: RefCell<HashMap<String, Vec<Keyframe>>> = RefCell::new(HashMap::new());
    static TIME: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Resets the keyframe registry and sets the sampling time (seconds). Called at the start of every build.
pub fn begin(time: Option<f32>) {
    KF.with(|k| k.borrow_mut().clear());
    TIME.with(|t| t.set(time.filter(|v| v.is_finite())));
}

/// True when a sampling time is set and at least one `@keyframes` rule is known.
pub fn active() -> bool {
    TIME.with(|t| t.get().is_some()) && KF.with(|k| !k.borrow().is_empty())
}

/// Cheap text check used by the GIF/frames renderer: does this source define any `@keyframes`?
pub fn mentions_keyframes(src: &str) -> bool {
    src.to_ascii_lowercase().contains("keyframes")
}

/// Called from the stylesheet parser at an `@`: consumes an `@keyframes` rule and returns the index after it.
pub fn try_keyframes(css: &str, i: usize) -> Option<usize> {
    let rest = &css[i..];
    let head: String = rest.chars().take(20).collect::<String>().to_ascii_lowercase();
    let skip = if head.starts_with("@keyframes") {
        10
    } else if head.starts_with("@-webkit-keyframes") {
        18
    } else {
        return None;
    };
    let open = rest.find('{')?;
    let name = rest[skip..open].trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    // balanced body
    let b = rest.as_bytes();
    let mut depth = 0;
    let mut end = None;
    for (k, &ch) in b.iter().enumerate().skip(open) {
        match ch {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(k);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.unwrap_or(rest.len());
    let body = &rest[open + 1..end.max(open + 1)];
    let mut kfs = Vec::new();
    let mut p = 0;
    while let Some(o) = body[p..].find('{') {
        let sel = &body[p..p + o];
        let Some(c) = body[p + o..].find('}') else { break };
        let decl_src = &body[p + o + 1..p + o + c];
        p += o + c + 1;
        let mut decls = Vec::new();
        let mut timing = None;
        for d in parse_declarations(decl_src) {
            if d.important {
                continue; // `!important` declarations are ignored inside keyframes
            }
            if d.name == "animation-timing-function" {
                timing = parse_timing(&d.value);
            } else if !d.name.starts_with("animation") && !d.name.starts_with("transition") {
                decls.push((d.name, d.value));
            }
        }
        for s in split_top(sel, ',') {
            let s = s.trim().to_ascii_lowercase();
            let off = match s.as_str() {
                "from" => Some(0.0),
                "to" => Some(1.0),
                _ => s.strip_suffix('%').and_then(|n| n.trim().parse::<f32>().ok()).filter(|v| (0.0..=100.0).contains(v)).map(|v| v / 100.0),
            };
            if let Some(offset) = off {
                kfs.push(Keyframe { offset, decls: decls.clone(), timing: timing.clone() });
            }
        }
    }
    if !name.is_empty() {
        KF.with(|k| k.borrow_mut().insert(name, kfs));
    }
    Some((i + end + 1).min(css.len()))
}

// ---------------------------------------------------------------------------------------------
// Timing functions
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Jump {
    Start,
    End,
    None,
    Both,
}

#[derive(Clone, Debug, PartialEq)]
enum Timing {
    Linear,
    Bezier(f32, f32, f32, f32),
    Steps(u32, Jump),
    Stops(Vec<(f32, f32)>),
}

const EASE: Timing = Timing::Bezier(0.25, 0.1, 0.25, 1.0);

fn parse_timing(s: &str) -> Option<Timing> {
    let s = s.trim().to_ascii_lowercase();
    match s.as_str() {
        "linear" => return Some(Timing::Linear),
        "ease" => return Some(EASE),
        "ease-in" => return Some(Timing::Bezier(0.42, 0.0, 1.0, 1.0)),
        "ease-out" => return Some(Timing::Bezier(0.0, 0.0, 0.58, 1.0)),
        "ease-in-out" => return Some(Timing::Bezier(0.42, 0.0, 0.58, 1.0)),
        "step-start" => return Some(Timing::Steps(1, Jump::Start)),
        "step-end" => return Some(Timing::Steps(1, Jump::End)),
        _ => {}
    }
    let (name, args) = split_function(&s)?;
    let parts = split_top(args, ',');
    match name.as_str() {
        "cubic-bezier" if parts.len() == 4 => {
            let v: Vec<f32> = parts.iter().filter_map(|p| p.trim().parse().ok()).collect();
            (v.len() == 4 && (0.0..=1.0).contains(&v[0]) && (0.0..=1.0).contains(&v[2])).then(|| Timing::Bezier(v[0], v[1], v[2], v[3]))
        }
        "steps" if !parts.is_empty() && parts.len() <= 2 => {
            let n: u32 = parts[0].trim().parse().ok()?;
            let j = match parts.get(1).map(|s| s.trim()) {
                None | Some("end") | Some("jump-end") => Jump::End,
                Some("start") | Some("jump-start") => Jump::Start,
                Some("jump-none") => Jump::None,
                Some("jump-both") => Jump::Both,
                _ => return None,
            };
            if n == 0 || (j == Jump::None && n < 2) {
                return None;
            }
            Some(Timing::Steps(n, j))
        }
        "linear" => {
            let mut pts: Vec<(f32, Option<f32>)> = vec![];
            for p in parts {
                let toks: Vec<&str> = p.split_whitespace().collect();
                let v: f32 = toks.first()?.parse().ok()?;
                let pos = |t: &str| t.strip_suffix('%')?.parse::<f32>().ok().map(|x| x / 100.0);
                match toks.len() {
                    1 => pts.push((v, None)),
                    2 => pts.push((v, Some(pos(toks[1])?))),
                    3 => {
                        pts.push((v, Some(pos(toks[1])?)));
                        pts.push((v, Some(pos(toks[2])?)));
                    }
                    _ => return None,
                }
            }
            if pts.len() < 2 {
                return None;
            }
            // fill positions: first 0, last 1, never decreasing, gaps evenly spaced
            let n = pts.len();
            if pts[0].1.is_none() {
                pts[0].1 = Some(0.0);
            }
            if pts[n - 1].1.is_none() {
                pts[n - 1].1 = Some(pts[..n - 1].iter().filter_map(|p| p.1).fold(1.0f32, f32::max));
            }
            let mut maxp = f32::MIN;
            for p in pts.iter_mut() {
                if let Some(x) = p.1 {
                    let x = x.max(maxp);
                    p.1 = Some(x);
                    maxp = x;
                }
            }
            let mut i = 0;
            while i < n {
                if pts[i].1.is_none() {
                    let a = i - 1;
                    let mut b = i;
                    while pts[b].1.is_none() {
                        b += 1;
                    }
                    let (pa, pb) = (pts[a].1.unwrap(), pts[b].1.unwrap());
                    for k in i..b {
                        pts[k].1 = Some(pa + (pb - pa) * (k - a) as f32 / (b - a) as f32);
                    }
                    i = b;
                } else {
                    i += 1;
                }
            }
            Some(Timing::Stops(pts.into_iter().map(|(v, p)| (p.unwrap(), v)).collect()))
        }
        _ => None,
    }
}

fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let (cx, cy) = (3.0 * x1, 3.0 * y1);
    let (bx, by) = (3.0 * (x2 - x1) - cx, 3.0 * (y2 - y1) - cy);
    let (ax, ay) = (1.0 - cx - bx, 1.0 - cy - by);
    let sx = |t: f32| ((ax * t + bx) * t + cx) * t;
    let dx = |t: f32| (3.0 * ax * t + 2.0 * bx) * t + cx;
    let mut t = x;
    for _ in 0..8 {
        let e = sx(t) - x;
        if e.abs() < 1e-6 {
            return ((ay * t + by) * t + cy) * t;
        }
        let d = dx(t);
        if d.abs() < 1e-6 {
            break;
        }
        t -= e / d;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    t = x;
    for _ in 0..40 {
        let e = sx(t);
        if (e - x).abs() < 1e-6 {
            break;
        }
        if e < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    ((ay * t + by) * t + cy) * t
}

fn ease(t: &Timing, x: f32) -> f32 {
    match t {
        Timing::Linear => x,
        Timing::Bezier(a, b, c, d) => {
            if x <= 0.0 {
                0.0
            } else if x >= 1.0 {
                1.0
            } else {
                bezier(*a, *b, *c, *d, x)
            }
        }
        Timing::Steps(n, j) => {
            let n = *n as f32;
            let x = x.clamp(0.0, 1.0);
            let mut step = (x * n).floor();
            if matches!(j, Jump::Start | Jump::Both) {
                step += 1.0;
            }
            let count = match j {
                Jump::Start | Jump::End => n,
                Jump::Both => n + 1.0,
                Jump::None => n - 1.0,
            };
            (step / count).clamp(0.0, 1.0)
        }
        Timing::Stops(p) => {
            if x <= p[0].0 {
                return p[0].1;
            }
            for w in p.windows(2) {
                if x < w[1].0 {
                    let span = w[1].0 - w[0].0;
                    return if span <= 0.0 { w[1].1 } else { w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / span };
                }
            }
            p[p.len() - 1].1
        }
    }
}

// ---------------------------------------------------------------------------------------------
// animation-* properties
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Dir {
    Normal,
    Reverse,
    Alternate,
    AltReverse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fill {
    None,
    Forwards,
    Backwards,
    Both,
}

#[derive(Clone, Debug)]
struct Spec {
    name: String,
    dur: f32,
    delay: f32,
    iters: f32,
    dir: Dir,
    fill: Fill,
    timing: Timing,
    paused: bool,
}

fn parse_time(s: &str) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix("ms") {
        return n.trim().parse::<f32>().ok().map(|v| v / 1000.0);
    }
    s.strip_suffix('s')?.trim().parse::<f32>().ok()
}

fn parse_dir(s: &str) -> Option<Dir> {
    Some(match s {
        "normal" => Dir::Normal,
        "reverse" => Dir::Reverse,
        "alternate" => Dir::Alternate,
        "alternate-reverse" => Dir::AltReverse,
        _ => return None,
    })
}

fn parse_fill(s: &str) -> Option<Fill> {
    Some(match s {
        "none" => Fill::None,
        "forwards" => Fill::Forwards,
        "backwards" => Fill::Backwards,
        "both" => Fill::Both,
        _ => return None,
    })
}

fn parse_iters(s: &str) -> Option<f32> {
    if s == "infinite" {
        return Some(f32::INFINITY);
    }
    s.parse::<f32>().ok().filter(|v| *v >= 0.0 && v.is_finite())
}

struct Lists {
    name: Vec<String>,
    dur: Vec<f32>,
    delay: Vec<f32>,
    iters: Vec<f32>,
    dir: Vec<Dir>,
    fill: Vec<Fill>,
    timing: Vec<Timing>,
    paused: Vec<bool>,
}

impl Lists {
    fn new() -> Lists {
        Lists { name: vec![], dur: vec![0.0], delay: vec![0.0], iters: vec![1.0], dir: vec![Dir::Normal], fill: vec![Fill::None], timing: vec![EASE], paused: vec![false] }
    }
}

fn list_of<T>(v: &str, f: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    let out: Vec<T> = split_top(v, ',').into_iter().map(|p| f(&p.trim().to_ascii_lowercase())).collect::<Option<_>>()?;
    (!out.is_empty()).then_some(out)
}

fn parse_specs<'a>(decls: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<Spec> {
    let mut l = Lists::new();
    for (n, v) in decls {
        match n {
            "animation" => {
                let items = split_top(v, ',');
                l = Lists { name: vec![], dur: vec![], delay: vec![], iters: vec![], dir: vec![], fill: vec![], timing: vec![], paused: vec![] };
                for item in items {
                    let (mut dur, mut delay, mut times) = (0.0, 0.0, 0);
                    let (mut iters, mut dir, mut fill, mut timing, mut paused) = (1.0, Dir::Normal, Fill::None, EASE, false);
                    let mut name: Option<String> = None;
                    for tok in split_top(item, ' ') {
                        let lo = tok.to_ascii_lowercase();
                        if let Some(t) = parse_time(&lo) {
                            if times == 0 {
                                dur = t;
                            } else if times == 1 {
                                delay = t;
                            }
                            times += 1;
                        } else if let Some(t) = parse_timing(&lo) {
                            timing = t;
                        } else if let Some(i) = parse_iters(&lo) {
                            iters = i;
                        } else if let Some(d) = parse_dir(&lo) {
                            dir = d;
                        } else if lo == "none" && name.is_none() {
                            name = Some("none".into());
                        } else if let Some(f) = parse_fill(&lo) {
                            fill = f;
                        } else if lo == "paused" || lo == "running" {
                            paused = lo == "paused";
                        } else if name.is_none() {
                            name = Some(tok.trim_matches(|c| c == '"' || c == '\'').to_string());
                        }
                    }
                    l.name.push(name.unwrap_or_else(|| "none".into()));
                    l.dur.push(dur);
                    l.delay.push(delay);
                    l.iters.push(iters);
                    l.dir.push(dir);
                    l.fill.push(fill);
                    l.timing.push(timing);
                    l.paused.push(paused);
                }
            }
            "animation-name" => l.name = split_top(v, ',').into_iter().map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string()).collect(),
            "animation-duration" => {
                if let Some(x) = list_of(v, parse_time) {
                    l.dur = x
                }
            }
            "animation-delay" => {
                if let Some(x) = list_of(v, parse_time) {
                    l.delay = x
                }
            }
            "animation-iteration-count" => {
                if let Some(x) = list_of(v, parse_iters) {
                    l.iters = x
                }
            }
            "animation-direction" => {
                if let Some(x) = list_of(v, parse_dir) {
                    l.dir = x
                }
            }
            "animation-fill-mode" => {
                if let Some(x) = list_of(v, parse_fill) {
                    l.fill = x
                }
            }
            "animation-timing-function" => {
                if let Some(x) = list_of(v, parse_timing) {
                    l.timing = x
                }
            }
            "animation-play-state" => {
                if let Some(x) = list_of(v, |s| match s {
                    "paused" => Some(true),
                    "running" => Some(false),
                    _ => None,
                }) {
                    l.paused = x
                }
            }
            _ => {}
        }
    }
    let mut out = vec![];
    for (i, name) in l.name.iter().enumerate() {
        if name == "none" || name.is_empty() {
            continue;
        }
        let pick = |len: usize| i % len;
        out.push(Spec {
            name: name.clone(),
            dur: l.dur[pick(l.dur.len())].max(0.0),
            delay: l.delay[pick(l.delay.len())],
            iters: l.iters[pick(l.iters.len())],
            dir: l.dir[pick(l.dir.len())],
            fill: l.fill[pick(l.fill.len())],
            timing: l.timing[pick(l.timing.len())].clone(),
            paused: l.paused[pick(l.paused.len())],
        });
    }
    out
}

/// Directed progress (0..=1 within one iteration) of `s` at `time`, or `None` when the animation has no effect.
fn progress(s: &Spec, time: f32) -> Option<f32> {
    let t = if s.paused { 0.0 } else { time };
    let local = t - s.delay;
    let (d, n) = (s.dur, s.iters);
    let (iter, simple): (f32, f32);
    if local < 0.0 {
        if !matches!(s.fill, Fill::Backwards | Fill::Both) {
            return None;
        }
        iter = 0.0;
        simple = 0.0;
    } else if d <= 0.0 || (n.is_finite() && local >= d * n) {
        if !matches!(s.fill, Fill::Forwards | Fill::Both) {
            return None;
        }
        if n == 0.0 {
            iter = 0.0;
            simple = 0.0;
        } else if n.fract() == 0.0 {
            iter = n - 1.0;
            simple = 1.0;
        } else {
            iter = n.floor();
            simple = n.fract();
        }
    } else {
        let overall = local / d;
        iter = overall.floor();
        simple = overall - iter;
    }
    let odd = (iter as i64) % 2 == 1;
    let backward = match s.dir {
        Dir::Normal => false,
        Dir::Reverse => true,
        Dir::Alternate => odd,
        Dir::AltReverse => !odd,
    };
    Some(if backward { 1.0 - simple } else { simple })
}

// ---------------------------------------------------------------------------------------------
// Value tokens and interpolation
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum K {
    Num(f32, String),
    Color(Rgba),
    Word(String),
    Func(String, Vec<N>),
    Raw(String),
}

#[derive(Clone, Debug)]
struct N {
    sep: char,
    k: K,
}

struct Cx<'a> {
    lctx: LenCtx,
    bx: (f32, f32),
    custom: &'a HashMap<String, String>,
}

fn fmt(v: f32) -> String {
    if !v.is_finite() || v.abs() < 1e-5 {
        return "0".into();
    }
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn parse_num_unit(p: &str) -> Option<(f32, String)> {
    let b = p.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
        i += 1;
    }
    if i == ds {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let v: f32 = p[..i].parse().ok()?;
    let unit = &p[i..];
    if unit == "%" || unit.chars().all(|c| c.is_ascii_alphabetic()) {
        Some((v, unit.to_ascii_lowercase()))
    } else {
        None
    }
}

const COLOR_FUNCS: &[&str] = &["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color", "color-mix", "light-dark"];

fn classify_piece(p: &str, depth: u32) -> Option<K> {
    if p.contains('"') || p.contains('\'') || p.to_ascii_lowercase().starts_with("url(") {
        return Some(K::Raw(p.to_string()));
    }
    if p.ends_with(')') {
        if let Some((name, args)) = split_function(p) {
            if COLOR_FUNCS.contains(&name.as_str()) {
                return parse_color(p, Rgba::BLACK).map(K::Color).or_else(|| Some(K::Raw(p.to_string())));
            }
            if matches!(name.as_str(), "calc" | "min" | "max" | "clamp" | "var" | "env" | "attr") || depth > 6 {
                return Some(K::Raw(p.to_string()));
            }
            return Some(K::Func(name, parse_seq(args, depth + 1)?));
        }
        return Some(K::Raw(p.to_string()));
    }
    if let Some((v, u)) = parse_num_unit(p) {
        return Some(K::Num(v, u));
    }
    if p.eq_ignore_ascii_case("currentcolor") {
        return Some(K::Word("currentcolor".into()));
    }
    if p.starts_with('#') {
        return parse_color(p, Rgba::BLACK).map(K::Color);
    }
    if p.chars().all(|c| c.is_ascii_alphabetic()) {
        if let Some(c) = parse_color(p, Rgba::BLACK) {
            return Some(K::Color(c));
        }
    }
    Some(K::Word(p.to_ascii_lowercase()))
}

fn parse_seq(s: &str, depth: u32) -> Option<Vec<N>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut pending = ' ';
    let mut sep_for_cur = ' ';
    let mut paren = 0i32;
    let mut quote: Option<char> = None;
    let flush = |cur: &mut String, out: &mut Vec<N>, sep: char| -> Option<()> {
        if !cur.is_empty() {
            let k = classify_piece(cur, depth)?;
            out.push(N { sep, k });
            cur.clear();
        }
        Some(())
    };
    for ch in s.trim().chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' => {
                paren += 1;
                cur.push(ch);
            }
            ')' => {
                paren -= 1;
                cur.push(ch);
            }
            c if paren <= 0 && (c.is_whitespace() || c == ',' || c == '/') => {
                if !cur.is_empty() {
                    flush(&mut cur, &mut out, sep_for_cur)?;
                    pending = ' ';
                }
                if c == ',' || c == '/' {
                    pending = c;
                }
                sep_for_cur = pending;
            }
            c => {
                if cur.is_empty() {
                    sep_for_cur = pending;
                }
                cur.push(c);
            }
        }
    }
    flush(&mut cur, &mut out, sep_for_cur)?;
    if let Some(f) = out.first_mut() {
        f.sep = ' ';
    }
    Some(out)
}

fn ser(nodes: &[N]) -> String {
    let mut s = String::new();
    for (i, n) in nodes.iter().enumerate() {
        if i > 0 {
            s.push_str(match n.sep {
                ',' => ", ",
                '/' => " / ",
                _ => " ",
            });
        }
        match &n.k {
            K::Num(v, u) => {
                s.push_str(&fmt(*v));
                s.push_str(u);
            }
            K::Color(c) => s.push_str(&color_str(*c)),
            K::Word(w) | K::Raw(w) => s.push_str(w),
            K::Func(name, args) => {
                s.push_str(name);
                s.push('(');
                s.push_str(&ser(args));
                s.push(')');
            }
        }
    }
    s
}

fn color_str(c: Rgba) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as i32;
    format!("rgba({}, {}, {}, {})", ch(c.r), ch(c.g), ch(c.b), fmt(c.a.clamp(0.0, 1.0)))
}

fn mix_color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    let al = l(a.a, b.a).clamp(0.0, 1.0);
    if al <= 0.0 {
        return Rgba::TRANSPARENT;
    }
    let ch = |x: f32, y: f32| (l(x * a.a, y * b.a) / al).clamp(0.0, 1.0);
    Rgba { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: al }
}

#[derive(Clone, Debug, PartialEq)]
enum Cls {
    Num(f32),
    Len(f32),
    Pct(f32),
    Ang(f32),
    Time(f32),
    Other(f32, String),
}

fn classify(v: f32, u: &str, cx: &Cx) -> Cls {
    match u {
        "" => Cls::Num(v),
        "%" => Cls::Pct(v),
        "deg" => Cls::Ang(v),
        "grad" => Cls::Ang(v * 0.9),
        "rad" => Cls::Ang(v.to_degrees()),
        "turn" => Cls::Ang(v * 360.0),
        "s" => Cls::Time(v),
        "ms" => Cls::Time(v / 1000.0),
        "px" | "em" | "rem" | "vw" | "vh" | "vmin" | "vmax" | "pt" | "pc" | "cm" | "mm" | "in" | "q" => {
            match crate::css::parse_px(&format!("{v}{u}"), &cx.lctx) {
                Some(px) => Cls::Len(px),
                None => Cls::Other(v, u.to_string()),
            }
        }
        _ => Cls::Other(v, u.to_string()),
    }
}

fn mix_num(a: (f32, &str), b: (f32, &str), t: f32, cx: &Cx) -> Option<K> {
    let l = |x: f32, y: f32| x + (y - x) * t;
    let (mut ca, mut cb) = (classify(a.0, a.1, cx), classify(b.0, b.1, cx));
    // a bare 0 adopts the other side's class
    let zero_like = |c: &Cls| match c {
        Cls::Len(_) => Cls::Len(0.0),
        Cls::Pct(_) => Cls::Pct(0.0),
        Cls::Ang(_) => Cls::Ang(0.0),
        Cls::Time(_) => Cls::Time(0.0),
        Cls::Other(_, u) => Cls::Other(0.0, u.clone()),
        Cls::Num(_) => Cls::Num(0.0),
    };
    if matches!(ca, Cls::Num(x) if x == 0.0) && !matches!(cb, Cls::Num(_)) {
        ca = zero_like(&cb);
    }
    if matches!(cb, Cls::Num(x) if x == 0.0) && !matches!(ca, Cls::Num(_)) {
        cb = zero_like(&ca);
    }
    if matches!(ca, Cls::Len(x) if x == 0.0) && matches!(cb, Cls::Pct(_)) {
        ca = Cls::Pct(0.0);
    }
    if matches!(cb, Cls::Len(x) if x == 0.0) && matches!(ca, Cls::Pct(_)) {
        cb = Cls::Pct(0.0);
    }
    Some(match (ca, cb) {
        (Cls::Num(x), Cls::Num(y)) => K::Num(l(x, y), String::new()),
        (Cls::Len(x), Cls::Len(y)) => K::Num(l(x, y), "px".into()),
        (Cls::Pct(x), Cls::Pct(y)) => K::Num(l(x, y), "%".into()),
        (Cls::Ang(x), Cls::Ang(y)) => K::Num(l(x, y), "deg".into()),
        (Cls::Time(x), Cls::Time(y)) => K::Num(l(x, y), "s".into()),
        (Cls::Len(x), Cls::Pct(y)) => K::Raw(format!("calc({}px + {}%)", fmt(x * (1.0 - t)), fmt(y * t))),
        (Cls::Pct(x), Cls::Len(y)) => K::Raw(format!("calc({}% + {}px)", fmt(x * (1.0 - t)), fmt(y * t))),
        (Cls::Other(x, u), Cls::Other(y, v)) if u == v => K::Num(l(x, y), u),
        _ => return None,
    })
}

fn mix_seq(a: &[N], b: &[N], t: f32, cx: &Cx) -> Option<Vec<N>> {
    if a.len() != b.len() {
        return None;
    }
    let mut out = Vec::with_capacity(a.len());
    for (x, y) in a.iter().zip(b) {
        if x.sep != y.sep {
            return None;
        }
        let k = match (&x.k, &y.k) {
            (K::Num(p, u), K::Num(q, v)) => mix_num((*p, u), (*q, v), t, cx)?,
            (K::Color(p), K::Color(q)) => K::Color(mix_color(*p, *q, t)),
            (K::Word(p), K::Word(q)) if p == q => K::Word(p.clone()),
            (K::Raw(p), K::Raw(q)) if p == q => K::Raw(p.clone()),
            (K::Func(p, pa), K::Func(q, qa)) if p == q => K::Func(p.clone(), mix_seq(pa, qa, t, cx)?),
            _ => return None,
        };
        out.push(N { sep: x.sep, k });
    }
    Some(out)
}

/// A copy of `nodes` with every number 0 and every color transparent (the neutral shadow).
fn zeroed(nodes: &[N]) -> Vec<N> {
    nodes
        .iter()
        .map(|n| N {
            sep: n.sep,
            k: match &n.k {
                K::Num(_, u) => K::Num(0.0, u.clone()),
                K::Color(_) => K::Color(Rgba::TRANSPARENT),
                K::Func(f, a) => K::Func(f.clone(), zeroed(a)),
                o => o.clone(),
            },
        })
        .collect()
}

fn groups(nodes: &[N]) -> Vec<Vec<N>> {
    let mut g: Vec<Vec<N>> = vec![];
    for n in nodes {
        if n.sep == ',' || g.is_empty() {
            g.push(vec![]);
        }
        g.last_mut().unwrap().push(n.clone());
    }
    g
}

fn join(g: Vec<Vec<N>>) -> Vec<N> {
    let mut out = vec![];
    for (i, mut grp) in g.into_iter().enumerate() {
        if let Some(f) = grp.first_mut() {
            f.sep = if i == 0 { ' ' } else { ',' };
        }
        out.extend(grp);
    }
    out
}

fn is_none(n: &[N]) -> bool {
    n.len() == 1 && matches!(&n[0].k, K::Word(w) if w == "none")
}

fn filter_identity(f: &N) -> N {
    let K::Func(name, args) = &f.k else { return f.clone() };
    let one = matches!(name.as_str(), "brightness" | "contrast" | "saturate" | "opacity");
    let args = match name.as_str() {
        "drop-shadow" => zeroed(args),
        _ => args
            .iter()
            .map(|a| N {
                sep: a.sep,
                k: match &a.k {
                    K::Num(_, u) => K::Num(if one { if u == "%" { 100.0 } else { 1.0 } } else { 0.0 }, u.clone()),
                    o => o.clone(),
                },
            })
            .collect(),
    };
    N { sep: f.sep, k: K::Func(name.clone(), args) }
}

fn transform_identity(f: &N) -> N {
    let K::Func(name, args) = &f.k else { return f.clone() };
    let scale = name.starts_with("scale");
    let ident_matrix = name == "matrix" || name == "matrix3d";
    let n = args.len();
    let args: Vec<N> = args
        .iter()
        .enumerate()
        .map(|(i, a)| N {
            sep: a.sep,
            k: match &a.k {
                K::Num(_, u) => {
                    let v = if scale {
                        1.0
                    } else if ident_matrix {
                        let diag = if n == 6 { i == 0 || i == 3 } else { i % 5 == 0 };
                        if diag { 1.0 } else { 0.0 }
                    } else {
                        0.0
                    };
                    K::Num(v, u.clone())
                }
                o => o.clone(),
            },
        })
        .collect();
    N { sep: f.sep, k: K::Func(name.clone(), args) }
}

/// Individual transform properties get a canonical, fixed arity so they interpolate.
fn canon_individual(prop: &str, v: &str) -> String {
    let t = v.trim();
    let none = t.eq_ignore_ascii_case("none");
    let toks: Vec<&str> = t.split_whitespace().collect();
    match prop {
        "translate" if none => "0px 0px".into(),
        "translate" if toks.len() == 1 => format!("{} 0px", toks[0]),
        "scale" if none => "1 1".into(),
        "scale" if toks.len() == 1 => format!("{0} {0}", toks[0]),
        "rotate" if none => "0deg".into(),
        _ => t.to_string(),
    }
}

fn funcs_match(a: &[N], b: &[N]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| matches!((&x.k, &y.k), (K::Func(p, _), K::Func(q, _)) if p == q))
}

// 2D matrix helpers (CSS matrix(a b c d e f))
type M = [f32; 6];

fn m_mul(p: M, q: M) -> M {
    [
        p[0] * q[0] + p[2] * q[1],
        p[1] * q[0] + p[3] * q[1],
        p[0] * q[2] + p[2] * q[3],
        p[1] * q[2] + p[3] * q[3],
        p[0] * q[4] + p[2] * q[5] + p[4],
        p[1] * q[4] + p[3] * q[5] + p[5],
    ]
}

fn tf_matrix(list: &[crate::style::Tf]) -> Option<M> {
    use crate::css::Len;
    use crate::style::Tf;
    let mut m: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for f in list {
        let n: M = match f {
            Tf::Translate(x, y) => {
                let px = |l: &Len| match l {
                    Len::Px(v) => Some(*v),
                    Len::Pct(_) | Len::Auto => None,
                };
                [1.0, 0.0, 0.0, 1.0, px(x)?, px(y)?]
            }
            Tf::Scale(x, y) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            Tf::Rotate(a) => [a.cos(), a.sin(), -a.sin(), a.cos(), 0.0, 0.0],
            Tf::Skew(x, y) => [1.0, y.tan(), x.tan(), 1.0, 0.0, 0.0],
            Tf::Matrix(v) => *v,
        };
        m = m_mul(m, n);
    }
    Some(m)
}

struct Dec {
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
    skew: f32,
    angle: f32,
}

fn decompose(m: M) -> Option<Dec> {
    let (mut a, mut b, mut c, mut d) = (m[0], m[1], m[2], m[3]);
    let mut sx = (a * a + b * b).sqrt();
    if sx == 0.0 {
        return None;
    }
    a /= sx;
    b /= sx;
    let mut skew = a * c + b * d;
    c -= skew * a;
    d -= skew * b;
    let sy = (c * c + d * d).sqrt();
    if sy == 0.0 {
        return None;
    }
    c /= sy;
    d /= sy;
    skew /= sy;
    if a * d - b * c < 0.0 {
        a = -a;
        b = -b;
        skew = -skew;
        sx = -sx;
    }
    Some(Dec { tx: m[4], ty: m[5], sx, sy, skew, angle: b.atan2(a) })
}

fn compose(d: &Dec) -> M {
    let r = [d.angle.cos(), d.angle.sin(), -d.angle.sin(), d.angle.cos(), 0.0, 0.0];
    let k = [1.0, 0.0, d.skew, 1.0, 0.0, 0.0];
    let s = [d.sx, 0.0, 0.0, d.sy, 0.0, 0.0];
    let t = [1.0, 0.0, 0.0, 1.0, d.tx, d.ty];
    m_mul(m_mul(m_mul(t, r), k), s)
}

fn mix_transform_matrix(a: &str, b: &str, t: f32, cx: &Cx) -> Option<String> {
    let la = crate::style::parse_transform(a, &cx.lctx)?;
    let lb = crate::style::parse_transform(b, &cx.lctx)?;
    let (da, mut db) = (decompose(tf_matrix(&la)?)?, decompose(tf_matrix(&lb)?)?);
    let mut aa = da.angle;
    let pi = std::f32::consts::PI;
    if (aa - db.angle).abs() > pi {
        if aa < db.angle {
            aa += 2.0 * pi;
        } else {
            db.angle += 2.0 * pi;
        }
    }
    let l = |x: f32, y: f32| x + (y - x) * t;
    let m = compose(&Dec { tx: l(da.tx, db.tx), ty: l(da.ty, db.ty), sx: l(da.sx, db.sx), sy: l(da.sy, db.sy), skew: l(da.skew, db.skew), angle: l(aa, db.angle) });
    Some(format!("matrix({}, {}, {}, {}, {}, {})", fmt(m[0]), fmt(m[1]), fmt(m[2]), fmt(m[3]), fmt(m[4]), fmt(m[5])))
}

fn mix_values(prop: &str, a: &str, b: &str, t: f32, cx: &Cx) -> Option<String> {
    let (a, b) = if matches!(prop, "translate" | "rotate" | "scale") { (canon_individual(prop, a), canon_individual(prop, b)) } else { (a.to_string(), b.to_string()) };
    let mut na = parse_seq(&a, 0)?;
    let mut nb = parse_seq(&b, 0)?;
    match prop {
        "box-shadow" | "text-shadow" => {
            let (mut ga, mut gb) = (if is_none(&na) { vec![] } else { groups(&na) }, if is_none(&nb) { vec![] } else { groups(&nb) });
            let n = ga.len().max(gb.len());
            for i in ga.len()..n {
                ga.push(zeroed(&gb[i]));
            }
            for i in gb.len()..n {
                gb.push(zeroed(&ga[i]));
            }
            na = join(ga);
            nb = join(gb);
            if na.is_empty() {
                return Some("none".into());
            }
        }
        "filter" | "backdrop-filter" => {
            if is_none(&na) {
                na.clear();
            }
            if is_none(&nb) {
                nb.clear();
            }
            let n = na.len().max(nb.len());
            for i in na.len()..n {
                na.push(filter_identity(&nb[i]));
            }
            for i in nb.len()..n {
                nb.push(filter_identity(&na[i]));
            }
            if n == 0 {
                return Some("none".into());
            }
            for n in na.iter_mut().chain(nb.iter_mut()) {
                n.sep = ' ';
            }
        }
        "transform" => {
            if is_none(&na) && !is_none(&nb) {
                na = nb.iter().map(transform_identity).collect();
            } else if is_none(&nb) && !is_none(&na) {
                nb = na.iter().map(transform_identity).collect();
            }
            if !funcs_match(&na, &nb) {
                return mix_transform_matrix(&a, &b, t, cx);
            }
        }
        "background-position" | "background-size" | "mask-position" | "mask-size" => {
            let (mut ga, mut gb) = (groups(&na), groups(&nb));
            let n = ga.len().max(gb.len());
            let (la, lb) = (ga.len(), gb.len());
            for i in la..n {
                ga.push(ga[i % la].clone());
            }
            for i in lb..n {
                gb.push(gb[i % lb].clone());
            }
            na = join(ga);
            nb = join(gb);
            // keywords: left/top = 0%, center = 50%, right/bottom = 100%
            for n in na.iter_mut().chain(nb.iter_mut()) {
                if let K::Word(w) = &n.k {
                    let p = match w.as_str() {
                        "left" | "top" => Some(0.0),
                        "center" => Some(50.0),
                        "right" | "bottom" => Some(100.0),
                        _ => None,
                    };
                    if let Some(p) = p {
                        n.k = K::Num(p, "%".into());
                    }
                }
            }
        }
        _ => {}
    }
    Some(ser(&mix_seq(&na, &nb, t, cx)?))
}

fn mix(prop: &str, a: &str, b: &str, t: f32, cx: &Cx) -> String {
    if t <= 0.0 {
        return a.to_string();
    }
    if t >= 1.0 {
        return b.to_string();
    }
    match prop {
        "visibility" => {
            let vis = |s: &str| s.trim().eq_ignore_ascii_case("visible");
            return if (vis(a) || vis(b)) && t > 0.0 && t < 1.0 { "visible".into() } else if t < 0.5 { a.into() } else { b.into() };
        }
        "display" => {
            let none = |s: &str| s.trim().eq_ignore_ascii_case("none");
            return if none(a) && !none(b) {
                b.into()
            } else if none(b) && !none(a) {
                a.into()
            } else if t < 0.5 {
                a.into()
            } else {
                b.into()
            };
        }
        _ => {}
    }
    if let Some(s) = mix_values(prop, a, b, t, cx) {
        return s;
    }
    if t < 0.5 {
        a.to_string()
    } else {
        b.to_string()
    }
}

// ---------------------------------------------------------------------------------------------
// Shorthand expansion and initial values
// ---------------------------------------------------------------------------------------------

fn box4(v: &str) -> Option<[String; 4]> {
    let p: Vec<&str> = split_top(v, ' ');
    let g = |i: usize| p[i].to_string();
    match p.len() {
        1 => Some([g(0), g(0), g(0), g(0)]),
        2 => Some([g(0), g(1), g(0), g(1)]),
        3 => Some([g(0), g(1), g(2), g(1)]),
        4 => Some([g(0), g(1), g(2), g(3)]),
        _ => None,
    }
}

fn expand(name: &str, v: &str) -> Vec<(String, String)> {
    let sides = ["top", "right", "bottom", "left"];
    let one = || vec![(name.to_string(), v.trim().to_string())];
    match name {
        "margin" | "padding" => match box4(v) {
            Some(b) => sides.iter().zip(b).map(|(s, x)| (format!("{name}-{s}"), x)).collect(),
            None => one(),
        },
        "border-width" | "border-color" => match box4(v) {
            Some(b) => {
                let suffix = &name[7..];
                sides.iter().zip(b).map(|(s, x)| (format!("border-{s}-{suffix}"), x)).collect()
            }
            None => one(),
        },
        "inset" => match box4(v) {
            Some(b) => sides.iter().zip(b).map(|(s, x)| (s.to_string(), x)).collect(),
            None => one(),
        },
        "border-radius" if !v.contains('/') => match box4(v) {
            Some(b) => ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"]
                .iter()
                .zip(b)
                .map(|(s, x)| (s.to_string(), x))
                .collect(),
            None => one(),
        },
        "gap" => {
            let p = split_top(v, ' ');
            match p.len() {
                1 => vec![("row-gap".into(), p[0].into()), ("column-gap".into(), p[0].into())],
                2 => vec![("row-gap".into(), p[0].into()), ("column-gap".into(), p[1].into())],
                _ => one(),
            }
        }
        _ => one(),
    }
}

fn initial(prop: &str, parent: &Style, parent_fs: f32) -> Option<String> {
    Some(
        match prop {
            "opacity" | "flex-shrink" | "fill-opacity" | "stroke-opacity" | "stroke-miterlimit" => "1",
            "stroke-width" => "1",
            "flex-grow" | "stroke-dashoffset" | "order" => "0",
            "transform" | "translate" | "rotate" | "scale" | "filter" | "backdrop-filter" | "box-shadow" | "text-shadow" | "clip-path" => "none",
            "letter-spacing" => "0px",
            "background-position" => "0% 0%",
            "background-color" => "transparent",
            "visibility" => "visible",
            "font-size" => return Some(format!("{parent_fs}px")),
            "color" => return Some(color_str(parent.color)),
            p if p.starts_with("margin-") || p.starts_with("padding-") || (p.starts_with("border-") && p.ends_with("-radius")) => "0px",
            _ => return None,
        }
        .to_string(),
    )
}

// ---------------------------------------------------------------------------------------------
// Sampling
// ---------------------------------------------------------------------------------------------

struct Entry {
    offset: f32,
    value: String,
    timing: Option<Timing>,
}

/// Per-property keyframe tracks of one animation, in first-appearance order.
fn tracks(kfs: &[Keyframe], cx: &Cx) -> Vec<(String, Vec<Entry>)> {
    let mut sorted: Vec<&Keyframe> = kfs.iter().collect();
    sorted.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(String, Vec<Entry>)> = vec![];
    for kf in sorted {
        for (n, v) in &kf.decls {
            let mut v = v.clone();
            if v.contains("var(") {
                match crate::style::substitute_vars(&v, cx.custom, 0) {
                    Some(s) => v = s,
                    None => continue,
                }
            }
            for (pn, pv) in expand(n, &v) {
                let pv = crate::values::math(&pn, &pv, &cx.lctx, cx.bx).to_string();
                let slot = match out.iter().position(|(p, _)| *p == pn) {
                    Some(i) => i,
                    None => {
                        out.push((pn.clone(), vec![]));
                        out.len() - 1
                    }
                };
                let list = &mut out[slot].1;
                match list.last_mut() {
                    Some(e) if (e.offset - kf.offset).abs() < 1e-6 => {
                        e.value = pv;
                        e.timing = kf.timing.clone();
                    }
                    _ => list.push(Entry { offset: kf.offset, value: pv, timing: kf.timing.clone() }),
                }
            }
        }
    }
    out
}

fn sample_track(prop: &str, mut list: Vec<Entry>, base: Option<String>, p: f32, default: &Timing, cx: &Cx) -> Option<String> {
    if list.is_empty() {
        return None;
    }
    if let Some(b) = &base {
        if list[0].offset > 0.0 {
            list.insert(0, Entry { offset: 0.0, value: b.clone(), timing: None });
        }
        if list[list.len() - 1].offset < 1.0 {
            list.push(Entry { offset: 1.0, value: b.clone(), timing: None });
        }
    }
    if p < list[0].offset {
        // no base to fill the gap with: hold the first keyframe's value
        return Some(list[0].value.clone());
    }
    let mut idx = 0;
    for (i, e) in list.iter().enumerate() {
        if e.offset <= p {
            idx = i;
        }
    }
    if idx + 1 >= list.len() {
        return Some(list[idx].value.clone());
    }
    let (a, b) = (&list[idx], &list[idx + 1]);
    let span = b.offset - a.offset;
    let local = if span <= 0.0 { 1.0 } else { ((p - a.offset) / span).clamp(0.0, 1.0) };
    let eased = ease(a.timing.as_ref().unwrap_or(default), local);
    Some(mix(prop, &a.value, &b.value, eased, cx))
}

fn active_samples(specs: &[Spec], time: f32) -> Vec<(Vec<Keyframe>, f32, Timing)> {
    let mut out = vec![];
    for s in specs {
        let Some(p) = progress(s, time) else { continue };
        let Some(kfs) = KF.with(|k| k.borrow().get(&s.name).cloned()) else { continue };
        out.push((kfs, p, s.timing.clone()));
    }
    out
}

/// Custom properties animate discretely. Returns the updated map when any changed.
pub fn custom(decls: &[(&str, &str)], current: &HashMap<String, String>) -> Option<HashMap<String, String>> {
    let time = TIME.with(|t| t.get())?;
    if !decls.iter().any(|(n, _)| n.starts_with("animation")) {
        return None;
    }
    let specs = parse_specs(decls.iter().filter(|(n, _)| !n.starts_with("--")).copied());
    let samples = active_samples(&specs, time);
    let mut out: Option<HashMap<String, String>> = None;
    for (kfs, p, timing) in samples {
        let mut sorted: Vec<&Keyframe> = kfs.iter().collect();
        sorted.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
        let mut props: Vec<String> = vec![];
        for k in &sorted {
            for (n, _) in &k.decls {
                if n.starts_with("--") && !props.contains(n) {
                    props.push(n.clone());
                }
            }
        }
        for prop in props {
            let mut es: Vec<(f32, String, Option<Timing>)> = vec![];
            for k in &sorted {
                if let Some((_, v)) = k.decls.iter().rev().find(|(n, _)| *n == prop) {
                    es.push((k.offset, v.clone(), k.timing.clone()));
                }
            }
            let base = current.get(&prop).cloned();
            if let Some(b) = &base {
                if es[0].0 > 0.0 {
                    es.insert(0, (0.0, b.clone(), None));
                }
                if es[es.len() - 1].0 < 1.0 {
                    es.push((1.0, b.clone(), None));
                }
            }
            let mut idx = 0;
            for (i, e) in es.iter().enumerate() {
                if e.0 <= p {
                    idx = i;
                }
            }
            let val = if idx + 1 >= es.len() {
                es[idx].1.clone()
            } else {
                let span = es[idx + 1].0 - es[idx].0;
                let local = if span <= 0.0 { 1.0 } else { ((p - es[idx].0) / span).clamp(0.0, 1.0) };
                let e = ease(es[idx].2.as_ref().unwrap_or(&timing), local);
                if e < 0.5 { es[idx].1.clone() } else { es[idx + 1].1.clone() }
            };
            out.get_or_insert_with(|| current.clone()).insert(prop, val);
        }
    }
    out
}

/// Appends the animated declarations for the current time to `list` (later declarations win in the cascade).
pub fn apply(list: Vec<(String, String)>, parent: &Style, lctx: &LenCtx, bx: (f32, f32), custom: &HashMap<String, String>) -> Vec<(String, String)> {
    let Some(time) = TIME.with(|t| t.get()) else { return list };
    if !list.iter().any(|(n, _)| n.starts_with("animation")) {
        return list;
    }
    let specs = parse_specs(list.iter().map(|(n, v)| (n.as_str(), v.as_str())));
    let samples = active_samples(&specs, time);
    if samples.is_empty() {
        return list;
    }
    let mut cx = Cx { lctx: *lctx, bx, custom };
    // base values (shorthands expanded, last declaration wins)
    let mut base: HashMap<String, String> = HashMap::new();
    for (n, v) in &list {
        for (pn, pv) in expand(n, v) {
            base.insert(pn, pv);
        }
    }
    let parent_fs = lctx.font_size;
    let mut animated: Vec<(String, String)> = vec![];
    let set = |animated: &mut Vec<(String, String)>, prop: String, val: String| {
        if let Some(e) = animated.iter_mut().find(|(n, _)| *n == prop) {
            e.1 = val;
        } else {
            animated.push((prop, val));
        }
    };
    // font-size first: em units in other properties resolve against the animated size
    let mut all: Vec<Vec<(String, Vec<Entry>, Timing, f32)>> = vec![];
    for (kfs, p, timing) in &samples {
        all.push(tracks(kfs, &cx).into_iter().map(|(n, e)| (n, e, timing.clone(), *p)).collect());
    }
    let own_fs = |base: &HashMap<String, String>| -> f32 {
        base.get("font-size")
            .and_then(|v| match crate::css::parse_len(v, lctx) {
                Some(crate::css::Len::Px(p)) => Some(p),
                Some(crate::css::Len::Pct(p)) => Some(parent_fs * p / 100.0),
                _ => None,
            })
            .unwrap_or(parent_fs)
    };
    cx.lctx.font_size = own_fs(&base);
    for pass in 0..2 {
        for tr in all.iter_mut() {
            for (prop, entries, timing, p) in tr.iter_mut() {
                let is_fs = prop == "font-size";
                if (pass == 0) != is_fs || prop.starts_with("--") {
                    continue;
                }
                let b = base.get(prop.as_str()).cloned().or_else(|| initial(prop, parent, parent_fs));
                let b = b.map(|s| crate::values::math(prop, &s, &cx.lctx, cx.bx).to_string());
                let es = std::mem::take(entries);
                if let Some(v) = sample_track(prop, es, b, *p, timing, &cx) {
                    if is_fs {
                        let v2 = v.trim().to_ascii_lowercase();
                        if let Some(px) = v2.strip_suffix("px").and_then(|n| n.parse::<f32>().ok()) {
                            cx.lctx.font_size = px;
                        }
                    }
                    set(&mut animated, prop.clone(), v);
                }
            }
        }
    }
    let mut out = list;
    // individual transform properties fold into `transform` (translate, rotate, scale, then transform)
    if animated.iter().any(|(n, _)| matches!(n.as_str(), "translate" | "rotate" | "scale")) {
        let pick = |n: &str, animated: &Vec<(String, String)>, out: &Vec<(String, String)>| -> Option<String> {
            animated.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).or_else(|| out.iter().rev().find(|(k, _)| k == n).map(|(_, v)| v.clone()))
        };
        let mut parts: Vec<String> = vec![];
        if let Some(v) = pick("translate", &animated, &out).filter(|v| !v.trim().eq_ignore_ascii_case("none")) {
            let t: Vec<&str> = v.split_whitespace().collect();
            parts.push(format!("translate({}, {})", t.first().copied().unwrap_or("0px"), t.get(1).copied().unwrap_or("0px")));
        }
        if let Some(v) = pick("rotate", &animated, &out).filter(|v| !v.trim().eq_ignore_ascii_case("none")) {
            parts.push(format!("rotate({})", v.trim()));
        }
        if let Some(v) = pick("scale", &animated, &out).filter(|v| !v.trim().eq_ignore_ascii_case("none")) {
            let t: Vec<&str> = v.split_whitespace().collect();
            parts.push(format!("scale({}, {})", t.first().copied().unwrap_or("1"), t.get(1).or(t.first()).copied().unwrap_or("1")));
        }
        if let Some(v) = pick("transform", &animated, &out).filter(|v| !v.trim().eq_ignore_ascii_case("none")) {
            parts.push(v);
        }
        out.retain(|(n, _)| !matches!(n.as_str(), "translate" | "rotate" | "scale"));
        animated.retain(|(n, _)| !matches!(n.as_str(), "translate" | "rotate" | "scale" | "transform"));
        animated.push(("transform".into(), if parts.is_empty() { "none".into() } else { parts.join(" ") }));
    }
    out.extend(animated);
    out
}

/// Applies animations to the attribute map of an `<svg>` descendant (CSS declarations are stored as attributes).
pub fn apply_attrs(a: &mut HashMap<String, String>) {
    if !active() || !a.keys().any(|k| k.starts_with("animation")) {
        return;
    }
    let mut list: Vec<(String, String)> = vec![];
    if let Some(v) = a.get("animation") {
        list.push(("animation".into(), v.clone()));
    }
    for (k, v) in a.iter() {
        if k.starts_with("animation") && k != "animation" {
            list.push((k.clone(), v.clone()));
        }
    }
    let base_style = Style::default();
    let lctx = LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 1200.0, vh: 630.0 };
    // attributes first, so animated values (appended last) override them
    let mut full: Vec<(String, String)> = a.iter().filter(|(k, _)| !k.starts_with("animation")).map(|(k, v)| (k.clone(), v.clone())).collect();
    full.extend(list);
    let empty = HashMap::new();
    let out = apply(full, &base_style, &lctx, (0.0, 0.0), &empty);
    a.clear();
    for (k, v) in out {
        a.insert(k, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx<'a>(c: &'a HashMap<String, String>) -> Cx<'a> {
        Cx { lctx: LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 1000.0, vh: 800.0 }, bx: (100.0, 100.0), custom: c }
    }

    #[test]
    fn timing_functions() {
        assert!((ease(&Timing::Linear, 0.3) - 0.3).abs() < 1e-6);
        let e = parse_timing("ease").unwrap();
        assert!((ease(&e, 0.5) - 0.8024).abs() < 0.01);
        let s = parse_timing("steps(4, jump-end)").unwrap();
        assert_eq!(ease(&s, 0.3), 0.25);
        assert_eq!(ease(&s, 1.0), 1.0);
        let s = parse_timing("steps(4, jump-start)").unwrap();
        assert_eq!(ease(&s, 0.0), 0.25);
        let s = parse_timing("steps(3, jump-both)").unwrap();
        assert_eq!(ease(&s, 0.0), 0.25);
        let s = parse_timing("steps(3, jump-none)").unwrap();
        assert_eq!(ease(&s, 0.5), 0.5);
        let l = parse_timing("linear(0, 0.25 25%, 1)").unwrap();
        assert!((ease(&l, 0.25) - 0.25).abs() < 1e-5);
        assert!((ease(&l, 0.625) - 0.625).abs() < 1e-5);
    }

    #[test]
    fn iteration_math() {
        let sp = parse_specs([("animation", "spin 2s linear 1s 2 alternate both")].into_iter());
        let s = &sp[0];
        assert_eq!(progress(s, 0.0), Some(0.0)); // backwards fill
        assert!((progress(s, 2.0).unwrap() - 0.5).abs() < 1e-5);
        assert!((progress(s, 4.0).unwrap() - 0.5).abs() < 1e-5); // second iteration runs backwards
        assert_eq!(progress(s, 10.0), Some(0.0)); // forwards fill after 2 alternating iterations
        let sp = parse_specs([("animation", "x 1s infinite")].into_iter());
        assert!((progress(&sp[0], 7.25).unwrap() - 0.25).abs() < 1e-4);
        let sp = parse_specs([("animation", "x 1s")].into_iter());
        assert_eq!(progress(&sp[0], 2.0), None);
    }

    #[test]
    fn mixing() {
        let c = HashMap::new();
        let cx = cx(&c);
        assert_eq!(mix("opacity", "0", "1", 0.25, &cx), "0.25");
        assert_eq!(mix("width", "10px", "20px", 0.5, &cx), "15px");
        assert_eq!(mix("width", "0px", "50%", 0.5, &cx), "25%");
        assert_eq!(mix("width", "10px", "50%", 0.5, &cx), "calc(5px + 25%)");
        assert_eq!(mix("color", "#000", "#fff", 0.5, &cx), "rgba(128, 128, 128, 1)");
        assert_eq!(mix("transform", "rotate(0deg)", "rotate(90deg)", 0.5, &cx), "rotate(45deg)");
        assert_eq!(mix("transform", "none", "scale(2)", 0.5, &cx), "scale(1.5)");
        assert!(mix("transform", "translate(10px, 0)", "rotate(90deg)", 0.0, &cx).starts_with("translate"));
        assert_eq!(mix("box-shadow", "none", "0 4px 8px rgba(0,0,0,1)", 0.5, &cx), "0 2px 4px rgba(0, 0, 0, 0.5)");
        assert_eq!(mix("filter", "none", "blur(10px)", 0.5, &cx), "blur(5px)");
        assert_eq!(mix("display", "none", "block", 0.2, &cx), "block");
        assert_eq!(mix("font-family", "a", "b", 0.7, &cx), "b");
    }
}
