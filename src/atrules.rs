//! atrules: `@media`, `@supports`, `@layer`, `@container` (+ ignored `@import`/`@charset`/`@namespace`).
//! Conditional rules are evaluated while the stylesheet is parsed, against the render viewport.

use crate::css::{Stylesheet, split_top, strip_comments};
use crate::html::{Dom, NodeId};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Env {
    pub width: f32,
    pub height: f32,
    pub dppx: f32,
}

#[derive(Default)]
struct State {
    env: Option<Env>,
    layers: Vec<String>,
    rule_layer: HashMap<usize, u32>,
    containers: HashMap<usize, Vec<(Option<String>, String)>>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

/// Sets the viewport used by media queries and clears per-document state. Call before parsing.
pub fn begin(width: f32, height: f32, scale: f32) {
    ST.with(|s| *s.borrow_mut() = State { env: Some(Env { width, height, dppx: scale }), ..State::default() });
    #[cfg(feature = "css-extra")]
    crate::cssx::begin(); // css-extra: per-document state
}

/// css-extra: number of declared layers (unlayered rules rank after all of them).
#[cfg(feature = "css-extra")]
pub fn layer_count() -> u32 {
    ST.with(|s| s.borrow().layers.len() as u32)
}

fn env() -> Env {
    ST.with(|s| s.borrow().env).unwrap_or(Env { width: 1200.0, height: 630.0, dppx: 1.0 })
}

/// Specificity bonus for a rule so that `@layer` order beats specificity; 0 when no layers exist.
pub fn rule_boost(order: usize) -> u32 {
    ST.with(|s| {
        let s = s.borrow();
        if s.layers.is_empty() {
            return 0;
        }
        s.rule_layer.get(&order).copied().unwrap_or(s.layers.len() as u32) * 1_000_000
    })
}

/// Same for inline `style=""` declarations (they sit above every layer).
pub fn inline_boost() -> u32 {
    ST.with(|s| {
        let s = s.borrow();
        if s.layers.is_empty() { 0 } else { s.layers.len() as u32 * 1_000_000 }
    })
}

/// Whether rule `order` passes its `@container` conditions for element `id`.
pub fn container_ok(order: usize, dom: &Dom, id: NodeId) -> bool {
    let conds = ST.with(|s| s.borrow().containers.get(&order).cloned());
    let Some(conds) = conds else { return true };
    for (name, cond) in conds {
        // css-extra: style() queries
        #[cfg(feature = "css-extra")]
        if cond.contains("style(") {
            if !crate::cssx::container_style_ok(&cond, dom, id) {
                return false;
            }
            continue;
        }
        let Some((w, h)) = crate::values::container_box(dom, id, name.as_deref()) else { return false };
        let e = Env { width: w, height: h, dppx: env().dppx };
        if !eval_cond(&cond, &|leaf| media_leaf(leaf, &e)) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------
// Parsing hook
// ---------------------------------------------------------------------------------------------

fn block_end(css: &str, open: usize) -> usize {
    // index just past the `}` matching the `{` at `open`
    let b = css.as_bytes();
    let mut depth = 0;
    let mut i = open;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                b'"' | b'\'' => quote = Some(c),
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    b.len()
}

/// Called by the stylesheet parser at an `@`. Returns the index to continue from when handled.
pub fn try_parse(css: &str, i: usize, sheet: &mut Stylesheet, order: &mut usize) -> Option<usize> {
    let rest = &css[i + 1..];
    let name_len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len());
    let name = rest[..name_len].to_ascii_lowercase();
    if !matches!(name.as_str(), "media" | "supports" | "layer" | "container" | "import" | "charset" | "namespace") {
        return None;
    }
    // prelude ends at the first `{` or `;` outside parens/quotes
    let b = css.as_bytes();
    let ps = i + 1 + name_len;
    let mut j = ps;
    let mut depth = 0;
    let mut quote: Option<u8> = None;
    let mut open = None;
    while j < b.len() {
        let c = b[j];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => depth += 1,
                b')' => depth -= 1,
                b';' if depth <= 0 => break,
                b'{' if depth <= 0 => {
                    open = Some(j);
                    break;
                }
                _ => {}
            }
        }
        j += 1;
    }
    let prelude = css[ps..j.min(css.len())].trim();
    let Some(open) = open else {
        // statement at-rule
        if name == "layer" {
            for n in prelude.split(',') {
                layer_rank(n.trim());
            }
        }
        return Some((j + 1).min(css.len()));
    };
    let end = block_end(css, open);
    let body = &css[open + 1..end.saturating_sub(1).max(open + 1)];
    let start_order = *order;
    match name.as_str() {
        "media" => {
            if eval_media(prelude) {
                crate::css::parse_into(body, sheet, order);
            }
        }
        "supports" => {
            if eval_supports(prelude) {
                crate::css::parse_into(body, sheet, order);
            }
        }
        "layer" => {
            let rank = layer_rank(prelude);
            crate::css::parse_into(body, sheet, order);
            ST.with(|s| {
                let mut s = s.borrow_mut();
                for o in start_order..*order {
                    s.rule_layer.entry(o).or_insert(rank);
                }
            });
        }
        "container" => {
            // [name] (condition)
            let (cname, cond) = match prelude.find('(') {
                Some(p) if p > 0 => {
                    let n = prelude[..p].trim();
                    (if n.is_empty() || n.eq_ignore_ascii_case("not") { None } else { Some(n.to_ascii_lowercase()) }, prelude[p..].to_string())
                }
                _ => (None, prelude.to_string()),
            };
            // css-extra: [name] style(...) queries
            #[cfg(feature = "css-extra")]
            let (cname, cond) = crate::cssx::container_prelude(prelude).unwrap_or((cname, cond));
            crate::css::parse_into(body, sheet, order);
            ST.with(|s| {
                let mut s = s.borrow_mut();
                for o in start_order..*order {
                    s.containers.entry(o).or_default().push((cname.clone(), cond.clone()));
                }
            });
        }
        _ => {}
    }
    Some(end)
}

fn layer_rank(name: &str) -> u32 {
    ST.with(|s| {
        let mut s = s.borrow_mut();
        let key = if name.is_empty() { format!("\u{0}anon{}", s.layers.len()) } else { name.to_string() };
        if let Some(p) = s.layers.iter().position(|n| *n == key) {
            return p as u32;
        }
        s.layers.push(key);
        (s.layers.len() - 1) as u32
    })
}

// ---------------------------------------------------------------------------------------------
// Condition grammar shared by @media / @supports / @container
// ---------------------------------------------------------------------------------------------

fn tokens(s: &str) -> Vec<String> {
    split_top(s.trim(), ' ').into_iter().map(String::from).collect()
}

/// Evaluates `[not|only] [type] and (..) or (..)` style conditions; `leaf` evaluates a bare
/// parenthesised feature (without the outer parens) or a media type.
pub fn eval_cond(s: &str, leaf: &dyn Fn(&str) -> bool) -> bool {
    let t = tokens(s);
    if t.is_empty() {
        return true;
    }
    let mut i = 0;
    let mut neg = false;
    if t[0].eq_ignore_ascii_case("not") {
        neg = true;
        i = 1;
    } else if t[0].eq_ignore_ascii_case("only") {
        i = 1;
    }
    let operand = |tok: &str| -> bool {
        let tok = tok.trim();
        if tok.starts_with('(') && tok.ends_with(')') {
            let inner = &tok[1..tok.len() - 1];
            let it = inner.trim_start();
            // nested condition?
            if it.starts_with('(') || it.to_ascii_lowercase().starts_with("not ") {
                eval_cond(inner, leaf)
            } else {
                leaf(inner)
            }
        } else {
            leaf(tok)
        }
    };
    let Some(first) = t.get(i) else { return !neg };
    let mut result = operand(first);
    i += 1;
    while i < t.len() {
        let op = t[i].to_ascii_lowercase();
        i += 1;
        let mut n = false;
        if t.get(i).is_some_and(|x| x.eq_ignore_ascii_case("not")) {
            n = true;
            i += 1;
        }
        let Some(tok) = t.get(i) else { break };
        let v = operand(tok) != n;
        i += 1;
        match op.as_str() {
            "and" => result = result && v,
            "or" => result = result || v,
            _ => return false,
        }
    }
    result != neg
}

// ---------------------------------------------------------------------------------------------
// @media
// ---------------------------------------------------------------------------------------------

pub fn eval_media(prelude: &str) -> bool {
    let e = env();
    let p = strip_comments(prelude);
    if p.trim().is_empty() {
        return true;
    }
    split_top(&p, ',').into_iter().any(|q| eval_cond(q, &|leaf| media_leaf(leaf, &e)))
}

fn len_px(s: &str) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    if s == "0" {
        return Some(0.0);
    }
    let e = env();
    for (u, k) in [
        ("px", 1.0),
        ("rem", 16.0),
        ("em", 16.0),
        ("vw", e.width / 100.0),
        ("vh", e.height / 100.0),
        ("vmin", e.width.min(e.height) / 100.0),
        ("vmax", e.width.max(e.height) / 100.0),
        ("pt", 96.0 / 72.0),
        ("pc", 16.0),
        ("cm", 96.0 / 2.54),
        ("mm", 96.0 / 25.4),
        ("in", 96.0),
        ("q", 96.0 / 101.6),
    ] {
        if let Some(n) = s.strip_suffix(u) {
            return n.trim().parse::<f32>().ok().map(|v| v * k);
        }
    }
    None
}

/// Numeric value of a media feature operand, given the feature it belongs to.
fn feature_operand(feature: &str, s: &str, e: &Env) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    match feature {
        "aspect-ratio" | "device-aspect-ratio" => match s.split_once('/') {
            Some((a, b)) => Some(a.trim().parse::<f32>().ok()? / b.trim().parse::<f32>().ok()?),
            None => s.parse().ok(),
        },
        "resolution" | "device-pixel-ratio" => {
            if let Some(n) = s.strip_suffix("dppx") {
                n.parse().ok()
            } else if let Some(n) = s.strip_suffix("dpi") {
                n.parse::<f32>().ok().map(|v| v / 96.0)
            } else if let Some(n) = s.strip_suffix("dpcm") {
                n.parse::<f32>().ok().map(|v| v * 2.54 / 96.0)
            } else if let Some(n) = s.strip_suffix('x') {
                n.parse().ok()
            } else {
                s.parse().ok()
            }
        }
        "color" | "monochrome" | "color-index" | "grid" => s.parse().ok(),
        _ => {
            let _ = e;
            len_px(&s)
        }
    }
}

fn feature_value(feature: &str, e: &Env) -> Option<f32> {
    Some(match feature {
        "width" | "device-width" => e.width,
        "height" | "device-height" => e.height,
        "aspect-ratio" | "device-aspect-ratio" => e.width / e.height,
        "resolution" | "device-pixel-ratio" => e.dppx,
        "color" => 8.0,
        "monochrome" | "color-index" | "grid" => 0.0,
        _ => return None,
    })
}

fn media_leaf(leaf: &str, e: &Env) -> bool {
    let leaf = leaf.trim();
    let lower = leaf.to_ascii_lowercase();
    // media types
    match lower.as_str() {
        "all" | "screen" => return true,
        "print" | "speech" | "tty" | "tv" | "projection" | "handheld" | "braille" | "embossed" | "aural" => return false,
        _ => {}
    }
    // range syntax
    if lower.contains(['<', '>']) || (lower.contains('=') && !lower.contains(':')) {
        return range(&lower, e);
    }
    if let Some((name, val)) = lower.split_once(':') {
        let (name, val) = (name.trim(), val.trim());
        let (base, kind) = if let Some(b) = name.strip_prefix("min-") {
            (b, 1)
        } else if let Some(b) = name.strip_prefix("max-") {
            (b, -1)
        } else {
            (name, 0)
        };
        if let Some(cur) = feature_value(base, e) {
            let Some(v) = feature_operand(base, val, e) else { return false };
            return match kind {
                1 => cur >= v - 1e-4,
                -1 => cur <= v + 1e-4,
                _ => (cur - v).abs() < 1e-3,
            };
        }
        return match base {
            "orientation" => (val == "portrait") == (e.height >= e.width),
            "prefers-color-scheme" => val == "light",
            "prefers-reduced-motion" | "prefers-contrast" | "prefers-reduced-transparency" => val == "no-preference",
            "forced-colors" | "inverted-colors" => val == "none",
            "hover" | "any-hover" | "pointer" | "any-pointer" => val == "none",
            "display-mode" => val == "browser",
            "scripting" => val == "none",
            "update" => val == "none",
            "overflow-block" | "overflow-inline" => val == "none",
            "color-gamut" => val == "srgb",
            "dynamic-range" => val == "standard",
            _ => false,
        };
    }
    // boolean feature
    match lower.as_str() {
        "color" => true,
        "width" | "height" | "aspect-ratio" | "resolution" => true,
        "monochrome" | "grid" | "hover" | "any-hover" | "pointer" | "any-pointer" | "color-index" => false,
        "orientation" => true,
        _ => false,
    }
}

fn range(s: &str, e: &Env) -> bool {
    // tokens: operand (op operand)+
    let mut parts: Vec<String> = vec![];
    let mut ops: Vec<String> = vec![];
    let mut cur = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '<' || c == '>' || c == '=' {
            let mut op = c.to_string();
            if i + 1 < cs.len() && cs[i + 1] == '=' && c != '=' {
                op.push('=');
                i += 1;
            }
            parts.push(cur.trim().to_string());
            cur.clear();
            ops.push(op);
        } else {
            cur.push(c);
        }
        i += 1;
    }
    parts.push(cur.trim().to_string());
    if parts.len() != ops.len() + 1 || ops.is_empty() {
        return false;
    }
    // find the feature operand
    let Some(fi) = parts.iter().position(|p| feature_value(p, e).is_some()) else { return false };
    let feat = parts[fi].clone();
    let cur_v = feature_value(&feat, e).unwrap();
    let mut vals = vec![];
    for (k, p) in parts.iter().enumerate() {
        vals.push(if k == fi { cur_v } else { match feature_operand(&feat, p, e) { Some(v) => v, None => return false } });
    }
    for (k, op) in ops.iter().enumerate() {
        let (a, b) = (vals[k], vals[k + 1]);
        let ok = match op.as_str() {
            "<" => a < b,
            "<=" => a <= b + 1e-4,
            ">" => a > b,
            ">=" => a >= b - 1e-4,
            "=" => (a - b).abs() < 1e-3,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------
// @supports
// ---------------------------------------------------------------------------------------------

/// Properties Sumi's cascade understands. Keep in sync with `style::apply` and the engineers' additions.
const SUPPORTED: &[&str] = &[
    "display", "position", "top", "right", "bottom", "left", "inset", "inset-inline", "inset-block", "width", "height", "min-width",
    "min-height", "max-width", "max-height", "aspect-ratio", "margin", "margin-top", "margin-right", "margin-bottom", "margin-left",
    "margin-inline", "margin-block", "padding", "padding-top", "padding-right", "padding-bottom", "padding-left", "padding-inline",
    "padding-block", "box-sizing", "border", "border-top", "border-right", "border-bottom", "border-left", "border-width",
    "border-style", "border-color", "border-radius", "overflow", "overflow-x", "overflow-y", "flex", "flex-direction", "flex-wrap",
    "flex-flow", "flex-grow", "flex-shrink", "flex-basis", "justify-content", "align-items", "align-self", "align-content",
    "place-items", "place-content", "place-self", "gap", "row-gap", "column-gap", "order", "z-index", "opacity", "visibility", "color",
    "background", "background-color", "background-image", "background-size", "background-position", "background-repeat", "box-shadow",
    "text-shadow", "transform", "transform-origin", "object-fit", "object-position", "font", "font-family", "font-size", "font-weight",
    "font-style", "line-height", "letter-spacing", "text-align", "text-transform", "text-decoration", "text-decoration-line",
    "white-space", "word-break", "overflow-wrap", "word-wrap", "text-overflow", "line-clamp", "-webkit-line-clamp", "all",
    "container", "container-type", "container-name", "inline-size", "block-size", "vertical-align",
];

fn supports_leaf(leaf: &str) -> bool {
    let l = leaf.trim();
    let lower = l.to_ascii_lowercase();
    if let Some(sel) = lower.strip_prefix("selector(") {
        let sel = sel.trim_end_matches(')');
        return crate::css::parse_selector(sel).is_some();
    }
    if lower.starts_with("font-tech(") || lower.starts_with("font-format(") {
        return false;
    }
    let Some((name, val)) = l.split_once(':') else { return false };
    let name = name.trim().to_ascii_lowercase();
    let val = val.trim().trim_end_matches("!important").trim().to_ascii_lowercase();
    if val.is_empty() {
        return false;
    }
    if name.starts_with("--") {
        return true;
    }
    if !SUPPORTED.contains(&name.as_str()) && !tier_supported(name.as_str()) {
        return false;
    }
    match name.as_str() {
        "display" => matches!(
            val.as_str(),
            "flex" | "inline-flex" | "none" | "grid" | "inline-grid" | "inline" | "block" | "inline-block" | "flow-root" | "list-item" | "contents" | "table" | "-webkit-box"
        ),
        "position" => matches!(val.as_str(), "static" | "relative" | "absolute" | "fixed" | "sticky"),
        _ => true,
    }
}

pub fn eval_supports(prelude: &str) -> bool {
    eval_cond(prelude, &supports_leaf)
}

/// Properties that only exist when an optional feature is compiled in (the full and max tiers), so `@supports`
/// answers honestly for the build it runs in.
fn tier_supported(name: &str) -> bool {
    let mut hit = false;
    macro_rules! tier {
        ($feat:literal, [$($p:literal),* $(,)?]) => {
            if cfg!(feature = $feat) && [$($p),*].contains(&name) {
                hit = true;
            }
        };
    }
    tier!("float", ["float", "clear", "shape-outside", "shape-margin"]);
    tier!("table", ["border-collapse", "border-spacing", "empty-cells", "caption-side", "table-layout"]);
    tier!("multicol", ["columns", "column-count", "column-width", "column-rule", "column-rule-width", "column-rule-style", "column-rule-color", "column-fill", "column-span", "break-inside", "break-before", "break-after", "orphans", "widows"]);
    tier!("css-animation", ["animation", "animation-name", "animation-duration", "animation-delay", "animation-iteration-count", "animation-direction", "animation-fill-mode", "animation-timing-function", "animation-play-state", "transition", "transition-property", "transition-duration", "transition-delay", "transition-timing-function"]);
    tier!("text-extra", ["font-synthesis", "font-synthesis-weight", "font-synthesis-style", "word-spacing", "text-indent", "tab-size", "text-align-last", "list-style", "list-style-type", "list-style-position"]);
    tier!("forms", ["accent-color", "appearance", "-webkit-appearance"]);
    tier!("css-extra", ["zoom", "overflow-clip-margin"]);
    hit
}
