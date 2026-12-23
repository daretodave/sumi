//! css-extra: newer CSS syntax. CSS nesting and gradient interpolation color spaces live here;
//! relative colors are in `cssx_color.rs` (a child of `colors`, which needs its private items).

use crate::css::{Declaration, Rule, Stylesheet, parse_declarations, parse_selector, split_top};
use crate::gradient::{ColorStop, Gradient};
use std::rc::Rc;

// ---------------------------------------------------------------------------------------------
// Nesting
// ---------------------------------------------------------------------------------------------

/// Index just past the `}` matching the `{` at `open` (quotes and parens respected).
fn block_end(css: &str, open: usize) -> usize {
    let b = css.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = open;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 1;
            } else if c == q {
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

/// Called by the stylesheet parser for a style rule starting at `i`. Handles nested blocks.
pub fn try_rule(css: &str, i: usize, sheet: &mut Stylesheet, order: &mut usize) -> Option<usize> {
    let open = i + css[i..].find('{')?;
    let end = block_end(css, open);
    let closed = end > open + 1 && css.as_bytes()[end - 1] == b'}';
    let body = &css[open + 1..if closed { end - 1 } else { end }];
    rule(sheet, css[i..open].trim(), body, order);
    Some(end)
}

fn emit(sheet: &mut Stylesheet, selectors: &str, decls: Vec<Declaration>, order: &mut usize) {
    if decls.is_empty() {
        return;
    }
    let decls = Rc::new(decls);
    for sel in split_top(selectors, ',') {
        if let Some(selector) = parse_selector(&scope_limit(sel)) {
            sheet.rules.push(Rule { selector, decls: decls.clone(), order: *order });
            *order += 1;
        }
    }
}

/// Handles `selectors { body }` where `selectors` is already fully resolved (no `&`).
fn rule(sheet: &mut Stylesheet, selectors: &str, body: &str, order: &mut usize) {
    if !body.contains('{') {
        emit(sheet, selectors, parse_declarations(body), order);
        return;
    }
    let b = body.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut start = 0;
    let mut pending = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 1;
            } else if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => quote = Some(c),
            b'(' => depth += 1,
            b')' => depth -= 1,
            b';' if depth <= 0 => {
                pending.push_str(&body[start..i]);
                pending.push(';');
                start = i + 1;
            }
            b'{' if depth <= 0 => {
                let prelude = body[start..i].trim();
                let end = block_end(body, i);
                let closed = end > i + 1 && b[end - 1] == b'}';
                let inner = &body[i + 1..if closed { end - 1 } else { end }];
                // declarations seen so far keep their place in the cascade order
                emit(sheet, selectors, parse_declarations(&std::mem::take(&mut pending)), order);
                nested(sheet, selectors, prelude, inner, order);
                start = end;
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if start < b.len() {
        pending.push_str(&body[start..]);
    }
    emit(sheet, selectors, parse_declarations(&pending), order);
}

fn nested(sheet: &mut Stylesheet, parent: &str, prelude: &str, inner: &str, order: &mut usize) {
    if let Some(at) = prelude.strip_prefix('@') {
        let name: String = at.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        if matches!(name.to_ascii_lowercase().as_str(), "media" | "supports" | "container" | "layer" | "scope") {
            // re-enter the normal at-rule path with the parent rule wrapped around the body
            let synth = format!("{} {{ {} {{ {} }} }}", prelude, parent, inner);
            crate::css::parse_into(&synth, sheet, order);
        }
        return;
    }
    let mut list = Vec::new();
    for sel in split_top(prelude, ',') {
        if sel.is_empty() {
            continue;
        }
        list.push(resolve(parent, sel));
    }
    if list.is_empty() {
        return;
    }
    rule(sheet, &list.join(", "), inner, order);
}

/// Substitutes `&` in one nested complex selector (adding the implicit `& ` when absent).
fn resolve(parent: &str, sel: &str) -> String {
    let scoped = sel.replace(":scope", "&");
    let sel = scoped.trim();
    let has_amp = sel.contains('&');
    let full = if has_amp { sel.to_string() } else { format!("& {}", sel) };
    // a single plain compound can be substituted textually; anything else behaves like :is()
    let simple = split_top(parent, ',').len() == 1 && split_top(parent, ' ').len() == 1 && !parent.contains(['>', '+', '~']);
    let rep = if simple { parent.to_string() } else { format!(":is({})", parent) };
    full.replace('&', &rep)
}

// ---------------------------------------------------------------------------------------------
// Gradient interpolation color spaces
// ---------------------------------------------------------------------------------------------

/// `in oklch [longer hue]` from a gradient's first argument, if present and not plain sRGB.
pub fn interp_spec(value: &str) -> Option<String> {
    let (_, args) = crate::css::split_function(value)?;
    let first = split_top(args, ',').into_iter().next()?.to_ascii_lowercase();
    let toks: Vec<&str> = first.split_whitespace().collect();
    let i = toks.iter().position(|t| *t == "in")?;
    let space = *toks.get(i + 1)?;
    let mut spec = format!("in {}", space);
    if toks.get(i + 3) == Some(&"hue") {
        spec.push_str(&format!(" {} hue", toks[i + 2]));
    }
    if matches!(space, "srgb" | "display-p3" | "a98-rgb" | "rec2020" | "prophoto-rgb") { None } else { Some(spec) }
}

/// Subdivides every adjacent stop pair so straight sRGB interpolation approximates `spec`.
pub fn apply_interp(g: &mut Gradient, spec: &str) {
    let stops = match g {
        Gradient::Linear { stops, .. } | Gradient::Radial { stops, .. } | Gradient::Conic { stops, .. } => stops,
    };
    const N: usize = 12;
    let mut out: Vec<ColorStop> = Vec::with_capacity(stops.len() * N);
    for (k, s) in stops.iter().enumerate() {
        if k > 0 && s.hint.is_none() {
            let a = stops[k - 1].color;
            if a != s.color {
                for j in 1..N {
                    let t = j as f32 / N as f32;
                    if let Some(c) = crate::colors::cssx_color::mix2(spec, a, s.color, t) {
                        out.push(ColorStop { color: c, pos: None, hint: None });
                    }
                }
            }
        }
        out.push(s.clone());
    }
    *stops = out;
}

// ---------------------------------------------------------------------------------------------
// At-rules: @property, @scope, @import data:
// ---------------------------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::HashMap;

struct Prop {
    syntax: String,
    inherits: bool,
    initial: Option<String>,
}

#[derive(Default)]
struct State {
    props: HashMap<String, Prop>,
    /// `@scope ... to (limit)` selector currently being expanded.
    limit: Option<String>,
    scope_root: Option<String>,
    /// Computed custom properties per node, for `@container style()`.
    custom: HashMap<usize, Rc<HashMap<String, String>>>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

/// Clears per-document state (called from `atrules::begin`).
pub fn begin() {
    ST.with(|s| *s.borrow_mut() = State::default());
    ZOOM.with(|z| z.borrow_mut().clear());
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return &s[1..s.len() - 1];
        }
    }
    s
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn data_url_text(u: &str) -> Option<String> {
    let rest = u.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let bytes = if meta.to_ascii_lowercase().ends_with(";base64") { b64(&percent_decode(data).iter().map(|&c| c as char).collect::<String>())? } else { percent_decode(data) };
    String::from_utf8(bytes).ok()
}

/// Called at an `@` for rules `atrules::try_parse` does not know. Returns the index to continue from.
pub fn try_at(css: &str, i: usize, sheet: &mut Stylesheet, order: &mut usize) -> Option<usize> {
    let rest = &css[i + 1..];
    let n = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len());
    let name = rest[..n].to_ascii_lowercase();
    if !matches!(name.as_str(), "property" | "scope" | "import") {
        return None;
    }
    let ps = i + 1 + n;
    let b = css.as_bytes();
    // prelude end: first `{` or `;` outside parens/quotes
    let (mut j, mut depth, mut quote) = (ps, 0i32, None::<u8>);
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
                b';' | b'{' if depth <= 0 => break,
                _ => {}
            }
        }
        j += 1;
    }
    let prelude = css[ps..j.min(css.len())].trim();
    if name == "import" {
        // only inlined `data:` stylesheets; anything else is skipped like before
        let t = prelude.to_string();
        let first = split_top(&t, ' ').into_iter().next().unwrap_or("");
        let url = match crate::css::split_function(first) {
            Some((f, a)) if f == "url" => unquote(a).to_string(),
            _ => unquote(first).to_string(),
        };
        if let Some(text) = data_url_text(&url) {
            let text = crate::css::strip_comments(&text);
            crate::css::parse_into(&text, sheet, order);
        }
        return Some((j + 1).min(css.len()));
    }
    if j >= b.len() || b[j] != b'{' {
        return Some((j + 1).min(css.len()));
    }
    let end = block_end(css, j);
    let closed = end > j + 1 && b[end - 1] == b'}';
    let body = &css[j + 1..if closed { end - 1 } else { end }];
    if name == "property" {
        if prelude.starts_with("--") {
            let mut p = Prop { syntax: "*".into(), inherits: true, initial: None };
            for d in parse_declarations(body) {
                match d.name.as_str() {
                    "syntax" => p.syntax = unquote(&d.value).to_string(),
                    "inherits" => p.inherits = d.value.trim().eq_ignore_ascii_case("true"),
                    "initial-value" => p.initial = Some(d.value.trim().to_string()),
                    _ => {}
                }
            }
            // a typed property needs an initial value to be valid
            if p.syntax.trim() == "*" || p.initial.is_some() {
                ST.with(|s| s.borrow_mut().props.insert(prelude.to_string(), p));
            }
        }
    } else {
        // @scope (<root>) [to (<limit>)] { ... }
        let t = prelude.trim();
        let (root, limit) = match t.to_ascii_lowercase().find(" to ") {
            Some(k) => (t[..k].trim(), Some(t[k + 4..].trim())),
            None => (t, None),
        };
        let strip = |x: &str| x.trim().strip_prefix('(').and_then(|y| y.strip_suffix(')')).map(|y| y.trim().to_string());
        if let Some(root) = strip(root) {
            let limit = limit.and_then(strip);
            let prev = ST.with(|s| {
                let mut s = s.borrow_mut();
                (s.limit.replace(limit.unwrap_or_default()), s.scope_root.replace(root.clone()))
            });
            rule(sheet, &root, body, order);
            ST.with(|s| {
                let mut s = s.borrow_mut();
                s.limit = prev.0;
                s.scope_root = prev.1;
            });
        }
    }
    Some(end)
}

/// Appends the `@scope ... to (limit)` exclusion to a selector expanded from a scoped rule.
fn scope_limit(sel: &str) -> String {
    ST.with(|s| {
        let s = s.borrow();
        match (&s.limit, &s.scope_root) {
            (Some(l), Some(root)) if !l.is_empty() && sel.trim() != root => format!("{}:not({}):not({} *)", sel.trim(), l, l),
            _ => sel.to_string(),
        }
    })
}

// ---------------------------------------------------------------------------------------------
// Registered custom properties
// ---------------------------------------------------------------------------------------------

pub fn has_registered() -> bool {
    ST.with(|s| !s.borrow().props.is_empty())
}

/// Non-inheriting registered properties start from their initial value on every element.
pub fn reset_noninherited(custom: &mut HashMap<String, String>) {
    ST.with(|s| {
        for (n, p) in &s.borrow().props {
            if !p.inherits {
                match &p.initial {
                    Some(v) => custom.insert(n.clone(), v.clone()),
                    None => custom.remove(n),
                };
            }
        }
    });
}

/// Replaces values that do not match their registered syntax and fills in initial values.
pub fn finalize_registered(custom: &mut HashMap<String, String>) {
    ST.with(|s| {
        for (n, p) in &s.borrow().props {
            let bad = match custom.get(n) {
                Some(v) => !v.contains("var(") && !syntax_matches(&p.syntax, v),
                None => true,
            };
            if bad {
                match &p.initial {
                    Some(v) => custom.insert(n.clone(), v.clone()),
                    None => custom.remove(n),
                };
            }
        }
    });
}

fn is_num(s: &str) -> bool {
    s.parse::<f32>().is_ok()
}

fn unit_of(v: &str) -> Option<(f32, String)> {
    let v = v.trim();
    let k = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(v.len());
    let n = v[..k].parse::<f32>().ok()?;
    Some((n, v[k..].to_ascii_lowercase()))
}

fn syntax_matches(syntax: &str, value: &str) -> bool {
    let v = value.trim();
    if matches!(v.to_ascii_lowercase().as_str(), "inherit" | "initial" | "unset" | "revert" | "revert-layer") {
        return true;
    }
    split_top(syntax.trim(), '|').into_iter().any(|alt| {
        let alt = alt.trim().trim_end_matches(['+', '#']);
        let calc = v.to_ascii_lowercase().starts_with("calc(") || v.to_ascii_lowercase().starts_with("min(") || v.to_ascii_lowercase().starts_with("max(") || v.to_ascii_lowercase().starts_with("clamp(");
        let len = |u: &str| matches!(u, "px" | "em" | "rem" | "vw" | "vh" | "vmin" | "vmax" | "pt" | "pc" | "cm" | "mm" | "in" | "q" | "ch" | "ex" | "cqw" | "cqh" | "cqi" | "cqb");
        let parts: Vec<&str> = if syntax.contains(['+', '#']) { v.split([' ', ',']).filter(|x| !x.is_empty()).collect() } else { vec![v] };
        parts.iter().all(|v| match alt {
            "*" => true,
            "<length>" => calc || unit_of(v).is_some_and(|(_, u)| len(&u)) || *v == "0",
            "<number>" => calc || is_num(v),
            "<integer>" => calc || v.parse::<i64>().is_ok(),
            "<percentage>" => calc || unit_of(v).is_some_and(|(_, u)| u == "%"),
            "<length-percentage>" => calc || *v == "0" || unit_of(v).is_some_and(|(_, u)| len(&u) || u == "%"),
            "<angle>" => calc || unit_of(v).is_some_and(|(_, u)| matches!(u.as_str(), "deg" | "rad" | "grad" | "turn")),
            "<time>" => calc || unit_of(v).is_some_and(|(_, u)| matches!(u.as_str(), "s" | "ms")),
            "<color>" => crate::css::parse_color(v, crate::css::Rgba::BLACK).is_some(),
            "<custom-ident>" => !v.is_empty() && !v.contains(' '),
            "<string>" => v.starts_with('"') || v.starts_with('\''),
            "<url>" => v.starts_with("url("),
            "<image>" => v.starts_with("url(") || v.contains("gradient("),
            kw => kw.eq_ignore_ascii_case(v),
        })
    })
}

/// Remembers an element's computed custom properties for `@container style()` queries.
pub fn record_custom(id: usize, custom: &Rc<HashMap<String, String>>) {
    if custom.is_empty() {
        return;
    }
    ST.with(|s| s.borrow_mut().custom.insert(id, custom.clone()));
}

/// Evaluates an `@container` condition containing `style(...)` against the parent's custom properties.
pub fn container_style_ok(cond: &str, dom: &crate::html::Dom, id: usize) -> bool {
    let parent = dom.nodes[id].parent;
    let vars = parent.and_then(|p| ST.with(|s| s.borrow().custom.get(&p).cloned()));
    crate::atrules::eval_cond(cond, &|leaf| {
        let l = leaf.trim();
        let Some(inner) = l.strip_prefix("style(").and_then(|x| x.strip_suffix(')')) else { return false };
        let inner = inner.trim();
        let (name, want) = match inner.split_once(':') {
            Some((n, v)) => (n.trim(), Some(v.trim())),
            None => (inner, None),
        };
        let have = vars.as_ref().and_then(|v| v.get(name)).map(|s| s.trim());
        match (have, want) {
            (Some(h), Some(w)) => h == w.trim_end_matches("!important").trim(),
            (Some(_), None) => true,
            _ => false,
        }
    })
}

// ---------------------------------------------------------------------------------------------
// Cascade helpers: important layers, revert / revert-layer
// ---------------------------------------------------------------------------------------------

/// `!important` declarations reverse the layer order (and unlayered ones become the weakest).
pub fn important_boost(boost: u32, important: bool) -> u32 {
    let n = crate::atrules::layer_count();
    if !important || n == 0 {
        return boost;
    }
    (n.saturating_sub(boost / 1_000_000)) * 1_000_000
}

type Entry<'a> = (bool, u32, usize, &'a Declaration);

/// Rolls back `revert` / `revert-layer` declarations (they are removed; the earlier cascade stays).
pub fn resolve_reverts(decls: &mut Vec<Entry<'_>>) {
    if !decls.iter().any(|d| {
        let v = d.3.value.trim();
        v.eq_ignore_ascii_case("revert") || v.eq_ignore_ascii_case("revert-layer")
    }) {
        return;
    }
    let mut k = 0;
    while k < decls.len() {
        let (imp, spec, _ord, d) = decls[k];
        let v = d.value.trim();
        let is_revert = v.eq_ignore_ascii_case("revert");
        let is_layer = v.eq_ignore_ascii_case("revert-layer");
        if !(is_revert || is_layer) {
            k += 1;
            continue;
        }
        let name = d.name.clone();
        let layer = spec / 1_000_000;
        let mut j = 0;
        let mut kk = k;
        while j < kk {
            let e = decls[j];
            let author = !(e.1 == 0 && e.2 < 1000 && !e.0);
            let same = e.3.name == name;
            let drop = same && if is_revert { author && e.0 == imp } else { e.0 == imp && e.1 / 1_000_000 == layer };
            if drop {
                decls.remove(j);
                kk -= 1;
            } else {
                j += 1;
            }
        }
        decls.remove(kk);
        k = kk;
    }
}

// ---------------------------------------------------------------------------------------------
// Value substitution: container query units, typed attr()
// ---------------------------------------------------------------------------------------------

fn fmt(v: f32) -> String {
    format!("{:.3}", v)
}

/// Rewrites `cq*` units and `attr()` in already var-substituted declaration values.
pub fn subst_values(list: &mut [(String, String)], dom: &crate::html::Dom, id: usize, vw: f32, vh: f32) {
    for (n, v) in list.iter_mut() {
        if v.contains("attr(") && n != "content" {
            if let Some(nv) = subst_attr(v, dom, id) {
                *v = nv;
            } else {
                *v = "unset".to_string();
                continue;
            }
        }
        let lv = v.to_ascii_lowercase();
        if lv.contains("cq") {
            *v = subst_cq(v, dom, id, vw, vh);
        }
    }
}

fn subst_cq(v: &str, dom: &crate::html::Dom, id: usize, vw: f32, vh: f32) -> String {
    let b = v.as_bytes();
    let (cw, ch) = crate::values::container_box(dom, id, None).unwrap_or((vw, vh));
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|x| x.is_ascii_digit())) {
            let st = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let prev_ident = st > 0 && (b[st - 1].is_ascii_alphabetic() || b[st - 1] == b'-' || b[st - 1] == b'_');
            let tail = v[i..].to_ascii_lowercase();
            let unit = ["cqmin", "cqmax", "cqw", "cqh", "cqi", "cqb"].into_iter().find(|u| tail.starts_with(u));
            if let (Some(u), false) = (unit, prev_ident) {
                let after = tail.as_bytes().get(u.len()).copied();
                if !after.is_some_and(|x| x.is_ascii_alphanumeric()) && let Ok(n) = v[st..i].parse::<f32>() {
                    let base = match u {
                        "cqw" | "cqi" => cw,
                        "cqh" | "cqb" => ch,
                        "cqmin" => cw.min(ch),
                        _ => cw.max(ch),
                    };
                    out.push_str(&format!("{}px", fmt(n * base / 100.0)));
                    i += u.len();
                    continue;
                }
            }
            out.push_str(&v[st..i]);
            continue;
        }
        let ch = v[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn subst_attr(v: &str, dom: &crate::html::Dom, id: usize) -> Option<String> {
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find("attr(") {
        if p > 0 && (rest.as_bytes()[p - 1].is_ascii_alphanumeric() || rest.as_bytes()[p - 1] == b'-') {
            out.push_str(&rest[..p + 5]);
            rest = &rest[p + 5..];
            continue;
        }
        out.push_str(&rest[..p]);
        let inner_start = p + 5;
        let mut depth = 1;
        let mut end = None;
        for (k, ch) in rest[inner_start..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(inner_start + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        let inner = &rest[inner_start..end];
        let (head, fallback) = match split_top(inner, ',').as_slice() {
            [h] => (h.to_string(), None),
            [h, f @ ..] => (h.to_string(), Some(f.join(","))),
            _ => return None,
        };
        let toks: Vec<&str> = head.split_whitespace().collect();
        let name = toks.first()?;
        let ty = toks.get(1).map(|t| t.to_ascii_lowercase());
        let val = dom.attr(id, name);
        let text = match val {
            Some(a) => {
                let a = a.trim();
                match ty.as_deref() {
                    None | Some("string") | Some("type(<string>)") => Some(format!("\"{}\"", a.replace('"', "\\\""))),
                    Some("raw-string") => Some(a.to_string()),
                    Some("color") | Some("type(<color>)") => Some(a.to_string()),
                    Some("url") | Some("type(<url>)") => Some(format!("url(\"{}\")", a)),
                    Some("number") | Some("integer") | Some("type(<number>)") | Some("type(<integer>)") => is_num(a).then(|| a.to_string()),
                    Some(t) if t.starts_with("type(") => Some(a.to_string()),
                    Some(unit) => is_num(a).then(|| format!("{}{}", a, if unit == "%" { "%" } else { unit })),
                }
            }
            None => None,
        };
        match text.or(fallback.map(|f| f.trim().to_string())) {
            Some(t) => out.push_str(&t),
            None => return None,
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Splits `[name] [not] style(...)` container preludes (the base parser would take `style` for a name).
pub fn container_prelude(prelude: &str) -> Option<(Option<String>, String)> {
    let idx = prelude.find("style(")?;
    let head = prelude[..idx].trim();
    if idx > 0 && !prelude.as_bytes()[idx - 1].is_ascii_whitespace() && !prelude[..idx].ends_with('(') {
        return None;
    }
    let mut name = None;
    let mut not = false;
    for t in head.split_whitespace() {
        if t.eq_ignore_ascii_case("not") {
            not = true;
        } else if !t.eq_ignore_ascii_case("and") && !t.eq_ignore_ascii_case("or") && !t.ends_with('(') {
            name = Some(t.to_ascii_lowercase());
        }
    }
    Some((name, format!("{}{}", if not { "not " } else { "" }, &prelude[idx..])))
}

/// `:lang(en, fr)` and `:dir(ltr|rtl)` as attribute selectors on the element or an ancestor.
pub fn lang_dir(name: &str, arg: &str, c: &mut crate::css::Compound, spec: &mut u32) -> bool {
    use crate::selectors::Simple;
    let mut list = Vec::new();
    if name == "lang" {
        for l in split_top(arg, ',') {
            let l = unquote(l).trim().to_ascii_lowercase();
            if l.is_empty() || l.contains(['"', '[', ']', ' ']) {
                return false;
            }
            for t in [format!("[lang|=\"{}\"]", l), format!("[lang|=\"{}\"] *", l)] {
                match parse_selector(&t) {
                    Some(s) => list.push(s),
                    None => return false,
                }
            }
        }
    } else {
        let d = arg.trim().to_ascii_lowercase();
        if d != "ltr" && d != "rtl" {
            return false;
        }
        for t in ["[dir=\"rtl\"]", "[dir=\"rtl\"] *"] {
            match parse_selector(t) {
                Some(s) => list.push(s),
                None => return false,
            }
        }
        *spec += 10;
        c.extra.push(if d == "rtl" { Simple::Is(list) } else { Simple::Not(list) });
        return true;
    }
    *spec += 10;
    c.extra.push(Simple::Is(list));
    true
}

// ---------------------------------------------------------------------------------------------
// Per-element style data: overflow-clip-margin, inline-flex shrink-to-fit
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct CssxStyle {
    pub clip: bool,
    pub clip_margin: f32,
    pub shrink: bool,
}

/// Property hook (`style::apply`). Returns true when the declaration is fully handled here.
pub fn apply(s: &mut crate::style::Style, name: &str, v: &str, lctx: &crate::css::LenCtx) -> bool {
    match name {
        "overflow" | "overflow-x" | "overflow-y" => {
            let clip = v.to_ascii_lowercase().split_whitespace().any(|t| t == "clip");
            if clip || s.cssx.as_ref().is_some_and(|c| c.clip) {
                Rc::make_mut(s.cssx.get_or_insert_with(Default::default)).clip = clip;
            }
            false
        }
        "overflow-clip-margin" => {
            let m = v.split_whitespace().find_map(|t| crate::css::parse_px(t, lctx)).unwrap_or(0.0);
            Rc::make_mut(s.cssx.get_or_insert_with(Default::default)).clip_margin = m.max(0.0);
            true
        }
        "display" => {
            let t = v.trim().to_ascii_lowercase();
            let shrink = t == "inline-flex" || t == "inline-grid";
            if shrink || s.cssx.as_ref().is_some_and(|c| c.shrink) {
                Rc::make_mut(s.cssx.get_or_insert_with(Default::default)).shrink = shrink;
            }
            false
        }
        _ => false,
    }
}

pub fn shrinks(s: &crate::style::Style) -> bool {
    s.cssx.as_ref().is_some_and(|c| c.shrink) && !crate::layout::standards::on()
}

pub fn clip_margin(s: &crate::style::Style) -> f32 {
    match &s.cssx {
        Some(c) if c.clip => c.clip_margin,
        _ => 0.0,
    }
}

/// `position: fixed` inside a transformed ancestor is positioned against that ancestor's padding box.
pub fn fix_fixed_in_transform(boxes: &mut [crate::layout::LBox], root: usize) {
    let is_fixed = |b: &crate::layout::LBox| b.style.ext.as_ref().is_some_and(|e| e.fixed);
    if !boxes.iter().any(is_fixed) || !boxes.iter().any(|b| !b.style.transform.is_empty()) {
        return;
    }
    fn rec(boxes: &mut [crate::layout::LBox], i: usize, ox: f32, oy: f32, cb: Option<(f32, f32, f32, f32)>) {
        let (ax, ay) = (ox + boxes[i].x, oy + boxes[i].y);
        let cb = if !boxes[i].style.transform.is_empty() {
            let b = &boxes[i];
            Some((ax + b.border[3], ay + b.border[0], b.w - b.border[1] - b.border[3], b.h - b.border[0] - b.border[2]))
        } else {
            cb
        };
        for c in boxes[i].children.clone() {
            if let (Some((cx, cy, cw, ch)), true) = (cb, boxes[c].style.ext.as_ref().is_some_and(|e| e.fixed)) {
                let inset = boxes[c].style.inset;
                let (w, h) = (boxes[c].w, boxes[c].h);
                if let Some(l) = inset[3].resolve(cw) {
                    boxes[c].x = cx + l - ax;
                } else if let Some(r) = inset[1].resolve(cw) {
                    boxes[c].x = cx + cw - r - w - ax;
                }
                if let Some(t) = inset[0].resolve(ch) {
                    boxes[c].y = cy + t - ay;
                } else if let Some(b) = inset[2].resolve(ch) {
                    boxes[c].y = cy + ch - b - h - ay;
                }
            }
            rec(boxes, c, ax, ay, cb);
        }
    }
    rec(boxes, root, 0.0, 0.0, None);
}

// ---------------------------------------------------------------------------------------------
// zoom
// ---------------------------------------------------------------------------------------------

thread_local! {
    static ZOOM: RefCell<HashMap<usize, f32>> = RefCell::new(HashMap::new());
}

fn parse_zoom(v: &str) -> Option<f32> {
    let v = v.trim();
    match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f32>().ok().map(|x| x / 100.0),
        None => v.parse::<f32>().ok(),
    }
    .filter(|z| *z > 0.0)
}

/// Applies `zoom` (own and inherited) to absolute lengths of one element's declarations.
pub fn apply_zoom(list: &mut Vec<(String, String)>, dom: &crate::html::Dom, id: usize) {
    let parent_z = dom.nodes[id].parent.and_then(|p| ZOOM.with(|z| z.borrow().get(&p).copied())).unwrap_or(1.0);
    let own = list.iter().rev().find(|(n, _)| n == "zoom").and_then(|(_, v)| parse_zoom(v));
    let eff = parent_z * own.unwrap_or(1.0);
    if (eff - 1.0).abs() > 1e-4 {
        ZOOM.with(|z| z.borrow_mut().insert(id, eff));
    }
    if (eff - 1.0).abs() < 1e-4 {
        return;
    }
    for (n, v) in list.iter_mut() {
        if n == "content" || n == "zoom" || n == "font-family" {
            continue;
        }
        let mut nv = scale_abs(v, eff);
        if n == "font-size" && let Some(z) = own {
            let t = nv.trim().to_ascii_lowercase();
            if t.ends_with("em") && !t.ends_with("rem") || t.ends_with('%') {
                nv = format!("calc({} * {})", nv, z);
            }
        }
        *v = nv;
    }
    if let Some(z) = own && !list.iter().any(|(n, _)| n == "font-size") {
        list.insert(0, ("font-size".to_string(), format!("{}%", z * 100.0)));
    }
}

fn scale_abs(v: &str, k: f32) -> String {
    let b = v.as_bytes();
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let st = i;
            i += 1;
            while i < b.len() && b[i] != c {
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push_str(&v[st..i]);
        } else if v[i..].to_ascii_lowercase().starts_with("url(") {
            let st = i;
            while i < b.len() && b[i] != b')' {
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push_str(&v[st..i]);
        } else if (c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|x| x.is_ascii_digit()))) && !(i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-' || b[i - 1] == b'_' || b[i - 1] == b'#')) {
            let st = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let us = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            let unit = v[us..i].to_ascii_lowercase();
            match (v[st..us].parse::<f32>(), unit.as_str()) {
                (Ok(n), "px" | "pt" | "pc" | "cm" | "mm" | "in" | "q") => out.push_str(&format!("{}{}", fmt(n * k), unit)),
                _ => out.push_str(&v[st..i]),
            }
        } else {
            let ch = v[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}
