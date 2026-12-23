//! text-extra: synthetic italic/bold, `font-synthesis`, and other text layout extras.

use crate::css::{parse_len, parse_number, parse_px, Len, LenCtx};
use crate::style::{Style, TextAlign};
use tiny_skia::Transform;

/// Per-element extras (inherited).
#[derive(Clone, Debug, PartialEq)]
pub struct Tx2 {
    pub synth_weight: bool,
    pub synth_style: bool,
    pub word_spacing: f32,
    /// text-indent: (px, percent of the containing width)
    pub indent: (f32, f32),
    pub hanging: bool,
    pub each_line: bool,
    /// tab-size in spaces
    pub tab: f32,
    pub align_last: Option<TextAlign>,
    /// list-style-type (inherited): keyword or a quoted custom string (kept with its quotes)
    pub list_kind: Option<String>,
    pub list_inside: bool,
    /// vertical-align shift in px (positive = up), default (non-standards) mode only.
    pub raise: f32,
    /// The marker of this list item (not inherited).
    pub marker: Option<Marker>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// Counter value (for counter styles).
    pub n: i32,
    pub kind: String,
    pub inside: bool,
}

impl Default for Tx2 {
    fn default() -> Self {
        Tx2 { synth_weight: true, synth_style: true, word_spacing: 0.0, indent: (0.0, 0.0), hanging: false, each_line: false, tab: 8.0, align_last: None, list_kind: None, list_inside: false, raise: 0.0, marker: None }
    }
}

/// Handles a property; called for names the core does not know.
pub fn apply(s: &mut Style, name: &str, lv: &str, raw: &str, lctx: &LenCtx) {
    let cur = || s.tx2.as_deref().cloned().unwrap_or_default();
    match name {
        "word-spacing" => {
            let mut t = cur();
            t.word_spacing = if lv == "normal" { 0.0 } else if let Some(p) = parse_px(lv, lctx) { p } else { return };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "text-indent" => {
            let mut t = cur();
            t.indent = (0.0, 0.0);
            t.hanging = false;
            t.each_line = false;
            let mut any = false;
            for w in lv.split_whitespace() {
                match w {
                    "hanging" => t.hanging = true,
                    "each-line" => t.each_line = true,
                    _ => match parse_len(w, lctx) {
                        Some(Len::Px(p)) => { t.indent.0 = p; any = true }
                        Some(Len::Pct(p)) => { t.indent.1 = p / 100.0; any = true }
                        _ => return,
                    },
                }
            }
            if !any { return }
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "tab-size" | "-moz-tab-size" => {
            let mut t = cur();
            t.tab = if let Some(n) = parse_number(lv).filter(|n| *n >= 0.0) { n } else if let Some(p) = parse_px(lv, lctx) { p / (lctx.font_size * 0.28).max(1.0) } else { return };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "vertical-align" => {
            if crate::layout::standards::on() {
                return;
            }
            let mut t = cur();
            t.raise = match lv {
                "baseline" => 0.0,
                "super" => s.font_size * 0.4,
                "sub" => -s.font_size * 0.24,
                "text-top" | "top" => s.font_size * 0.2,
                "text-bottom" | "bottom" => -s.font_size * 0.2,
                "middle" => s.font_size * 0.25,
                _ => match parse_len(lv, lctx) {
                    Some(Len::Px(p)) => p,
                    Some(Len::Pct(p)) => p / 100.0 * s.font_size * 1.2,
                    _ => return,
                },
            };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "list-style-type" | "list-style-position" | "list-style" => {
            let mut t = cur();
            let toks = split_tokens(raw.trim());
            let mut any = false;
            for tok in toks {
                let l = tok.to_ascii_lowercase();
                match l.as_str() {
                    "inside" => { t.list_inside = true; any = true }
                    "outside" => { t.list_inside = false; any = true }
                    _ if l.starts_with("url(") || l.contains("gradient(") => {}
                    _ if name == "list-style-position" => return,
                    _ if tok.starts_with('"') || tok.starts_with('\'') => { t.list_kind = Some(tok.clone()); any = true }
                    _ if l.chars().all(|c| c.is_ascii_alphabetic() || c == '-') => { t.list_kind = Some(l); any = true }
                    _ => return,
                }
            }
            if !any { return }
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "text-align-last" => {
            let mut t = cur();
            t.align_last = match lv {
                "auto" => None,
                "left" | "start" => Some(TextAlign::Left),
                "right" | "end" => Some(TextAlign::Right),
                "center" => Some(TextAlign::Center),
                "justify" => Some(TextAlign::Justify),
                _ => return,
            };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        _ => {}
    }
    if name == "font-synthesis" {
        let mut t = Tx2 { synth_weight: false, synth_style: false, ..Tx2::default() };
        if lv != "none" {
            for w in lv.split_whitespace() {
                match w {
                    "weight" => t.synth_weight = true,
                    "style" => t.synth_style = true,
                    "small-caps" | "position" => {}
                    _ => return,
                }
            }
        }
        s.tx2 = Some(std::rc::Rc::new(t));
    } else if name == "font-synthesis-weight" || name == "font-synthesis-style" {
        let on = match lv {
            "auto" => true,
            "none" => false,
            _ => return,
        };
        let mut t = s.tx2.as_deref().cloned().unwrap_or_default();
        if name.ends_with("weight") { t.synth_weight = on } else { t.synth_style = on }
        s.tx2 = Some(std::rc::Rc::new(t));
    }
}

/// Oblique skew about 14 degrees (outline space is y-down, so the top moves right).
pub fn skew() -> Transform {
    Transform::from_row(1.0, 0.0, -0.2493, 1.0, 0.0, 0.0)
}

/// Whether synthetic italic / bold are needed for a glyph: (italic, bold).
pub fn needs(eng: &crate::text::TextEngine, font_id: cosmic_text::fontdb::ID, italic: bool, weight: u16, tx: Option<&Tx2>) -> (bool, bool) {
    let Some(face) = eng.fs.db().face(font_id) else { return (false, false) };
    let (ws, ss) = tx.map(|t| (t.synth_weight, t.synth_style)).unwrap_or((true, true));
    let it = italic && ss && face.style == cosmic_text::fontdb::Style::Normal;
    let bd = ws && weight >= 600 && face.weight.0 < 600;
    (it, bd)
}

/// Expands tab characters to the next tab stop (columns restart at each newline).
pub fn expand_tabs(text: &str, tab: f32) -> String {
    if !text.contains('\t') {
        return text.to_string();
    }
    let n = tab.round().max(1.0) as usize;
    let mut out = String::new();
    let mut col = 0usize;
    for c in text.chars() {
        match c {
            '\t' => {
                let k = n - col % n;
                out.extend(std::iter::repeat_n(' ', k));
                col += k;
            }
            '\n' => {
                out.push(c);
                col = 0;
            }
            _ => {
                out.push(c);
                col += 1;
            }
        }
    }
    out
}


fn split_tokens(v: &str) -> Vec<String> {
    let (mut out, mut cur, mut q, mut depth) = (vec![], String::new(), None::<char>, 0);
    for c in v.chars() {
        match (q, c) {
            (Some(qc), _) if c == qc => { cur.push(c); q = None }
            (Some(_), _) => cur.push(c),
            (None, '"' | '\'') => { cur.push(c); q = Some(c) }
            (None, '(') => { depth += 1; cur.push(c) }
            (None, ')') => { depth -= 1; cur.push(c) }
            (None, c) if c.is_whitespace() && depth == 0 => { if !cur.is_empty() { out.push(std::mem::take(&mut cur)) } }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() { out.push(cur) }
    out
}

/// Called after a style is computed (standards mode): attaches the marker of `display:list-item` elements.
pub fn list_marker(dom: &crate::html::Dom, id: usize, s: &mut Style, is_item: bool) {
    let mut t = s.tx2.as_deref().cloned().unwrap_or_default();
    t.marker = None;
    if is_item {
        let kind = t.list_kind.clone().unwrap_or_else(|| "disc".into());
        let parent = dom.nodes[id].parent;
        let (mut n, mut step) = (1i32, 1i32);
        if let Some(p) = parent {
            let items: Vec<usize> = dom.nodes[p].children.iter().copied().filter(|&c| dom.tag(c) == Some("li")).collect();
            let rev = dom.tag(p) == Some("ol") && dom.attr(p, "reversed").is_some();
            if rev { step = -1; n = items.len() as i32 }
            if let Some(v) = dom.attr(p, "start").and_then(|v| v.trim().parse::<i32>().ok()) { n = v }
            for &c in &items {
                if let Some(v) = dom.attr(c, "value").and_then(|v| v.trim().parse::<i32>().ok()) { n = v }
                if c == id { break }
                n += step;
            }
            if !items.contains(&id) { n = 1 }
        }
        t.marker = Some(Marker { n, kind, inside: t.list_inside });
    }
    if t == Tx2::default() { s.tx2 = None } else { s.tx2 = Some(std::rc::Rc::new(t)) }
}

/// Style inheritance: everything but the marker.
pub fn inherit(p: &Option<std::rc::Rc<Tx2>>) -> Option<std::rc::Rc<Tx2>> {
    match p {
        Some(t) if t.marker.is_some() => {
            let mut c = (**t).clone();
            c.marker = None;
            Some(std::rc::Rc::new(c))
        }
        o => o.clone(),
    }
}

fn alpha(n: i32, base: u8, offset: bool) -> String {
    let _ = offset;
    if n < 1 { return n.to_string() }
    let mut n = n as u32;
    let mut out = vec![];
    while n > 0 {
        n -= 1;
        out.push((base + (n % 26) as u8) as char);
        n /= 26;
    }
    out.iter().rev().collect()
}

fn roman(n: i32, upper: bool) -> String {
    if !(1..4000).contains(&n) { return n.to_string() }
    let t = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let (mut n, mut o) = (n, String::new());
    for (v, s) in t {
        while n >= v { o.push_str(s); n -= v }
    }
    if upper { o.to_uppercase() } else { o }
}

fn greek(n: i32) -> String {
    const G: [char; 24] = ['α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'ι', 'κ', 'λ', 'μ', 'ν', 'ξ', 'ο', 'π', 'ρ', 'σ', 'τ', 'υ', 'φ', 'χ', 'ψ', 'ω'];
    if n < 1 { return n.to_string() }
    let mut n = n as usize;
    let mut out = vec![];
    while n > 0 { n -= 1; out.push(G[n % 24]); n /= 24 }
    out.iter().rev().collect()
}

/// The marker text for a counter style or custom string; None for shape markers (disc, circle, square) and `none`.
pub fn label(kind: &str, n: i32) -> Option<String> {
    let k = kind.trim();
    if k.starts_with('"') || k.starts_with('\'') {
        return Some(k.trim_matches(|c| c == '"' || c == '\'').to_string());
    }
    Some(match k {
        "disc" | "circle" | "square" | "none" => return None,
        "decimal-leading-zero" => if (0..10).contains(&n) { format!("0{n}. ") } else { format!("{n}. ") },
        "lower-alpha" | "lower-latin" => format!("{}. ", alpha(n, b'a', false)),
        "upper-alpha" | "upper-latin" => format!("{}. ", alpha(n, b'A', false)),
        "lower-roman" => format!("{}. ", roman(n, false)),
        "upper-roman" => format!("{}. ", roman(n, true)),
        "lower-greek" => format!("{}. ", greek(n)),
        _ => format!("{n}. "),
    })
}

/// Glyph used for shape markers drawn inline (`list-style-position: inside`).
pub fn shape_glyph(kind: &str) -> &'static str {
    match kind { "circle" => "\u{25e6}\u{2002} ", "square" => "\u{25aa}\u{2002} ", _ => "\u{2022}\u{2002} " }
}
