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
        if let Some(selector) = parse_selector(sel) {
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
    let sel = sel.trim();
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
