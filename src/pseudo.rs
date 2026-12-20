//! Pseudo-element generation (`::before`, `::after`, `::first-letter`) and CSS counters.
//!
//! Pseudo-elements are materialised as synthetic DOM elements (tag `::before` etc.) before the cascade, so they
//! style, inherit and lay out like ordinary children. Selectors with a pseudo-element match only those nodes
//! (see selectors.rs). Documents without pseudo-element rules pay nothing.

use crate::css::{parse_declarations, split_top, Stylesheet};
use crate::html::{Dom, Node, NodeId, NodeKind};
use crate::selectors::{matches_selector, PseudoKind};
use std::collections::HashMap;

struct St<'a> {
    sheet: &'a Stylesheet,
    /// Indices of rules that mention content/counter/quotes properties.
    rel: Vec<usize>,
    counters: HashMap<String, Vec<(i32, NodeId)>>,
    quote_depth: usize,
    has_first_letter: bool,
}

pub fn expand(dom: &mut Dom, sheet: &Stylesheet) {
    if !sheet.rules.iter().any(|r| r.selector.pseudo.is_some()) {
        return;
    }
    let rel = sheet
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.decls.iter().any(|d| matches!(d.name.as_str(), "content" | "counter-reset" | "counter-increment" | "counter-set" | "quotes")))
        .map(|(i, _)| i)
        .collect();
    let has_first_letter = sheet.rules.iter().any(|r| r.selector.pseudo == Some(PseudoKind::FirstLetter));
    let mut st = St { sheet, rel, counters: HashMap::new(), quote_depth: 0, has_first_letter };
    let kids = dom.nodes[0].children.clone();
    for c in kids {
        walk(dom, &mut st, c);
    }
}

/// Last-wins cascade of a single property for an element (or one of its pseudo-elements).
fn prop(dom: &Dom, st: &St, el: NodeId, pk: Option<PseudoKind>, name: &str) -> Option<String> {
    let mut best: Option<((bool, u32, usize), String)> = None;
    let mut consider = |key: (bool, u32, usize), v: &str| {
        if best.as_ref().is_none_or(|(k, _)| key >= *k) {
            best = Some((key, v.to_string()));
        }
    };
    for &ri in &st.rel {
        let r = &st.sheet.rules[ri];
        if r.selector.pseudo != pk || !matches_selector(&r.selector, dom, el) {
            continue;
        }
        for d in r.decls.iter().filter(|d| d.name == name) {
            consider((d.important, r.selector.specificity, 1000 + r.order), &d.value);
        }
    }
    if pk.is_none() {
        if let Some(s) = dom.attr(el, "style") {
            for d in parse_declarations(s).iter().filter(|d| d.name == name) {
                consider((d.important, 100_000, 0), &d.value);
            }
        }
    }
    best.map(|(_, v)| v)
}

fn parse_pairs(v: &str, default: i32) -> Vec<(String, i32)> {
    let toks: Vec<&str> = v.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if toks[i].eq_ignore_ascii_case("none") {
            i += 1;
            continue;
        }
        let name = toks[i].to_string();
        i += 1;
        let mut n = default;
        if let Some(Ok(x)) = toks.get(i).map(|t| t.parse::<i32>()) {
            n = x;
            i += 1;
        }
        out.push((name, n));
    }
    out
}

/// Applies counter-reset / increment / set declared for `el` (or a pseudo-element of it).
fn apply_counters(dom: &Dom, st: &mut St, el: NodeId, pk: Option<PseudoKind>) {
    let scope = if pk.is_some() { el } else { dom.nodes[el].parent.unwrap_or(0) };
    if let Some(v) = prop(dom, st, el, pk, "counter-reset") {
        for (n, x) in parse_pairs(&v, 0) {
            let list = st.counters.entry(n).or_default();
            match list.last_mut() {
                Some(last) if last.1 == scope => last.0 = x,
                _ => list.push((x, scope)),
            }
        }
    }
    if let Some(v) = prop(dom, st, el, pk, "counter-increment") {
        for (n, x) in parse_pairs(&v, 1) {
            let list = st.counters.entry(n).or_default();
            if list.is_empty() {
                list.push((0, scope));
            }
            list.last_mut().unwrap().0 += x;
        }
    }
    if let Some(v) = prop(dom, st, el, pk, "counter-set") {
        for (n, x) in parse_pairs(&v, 0) {
            let list = st.counters.entry(n).or_default();
            if list.is_empty() {
                list.push((0, scope));
            }
            list.last_mut().unwrap().0 = x;
        }
    }
}

fn walk(dom: &mut Dom, st: &mut St, el: NodeId) {
    if !matches!(&dom.nodes[el].kind, NodeKind::Element { tag, .. } if !tag.starts_with("::")) {
        return;
    }
    apply_counters(dom, st, el, None);
    let kids = dom.nodes[el].children.clone();
    let before = make_pseudo(dom, st, el, PseudoKind::Before);
    let mut letter_ok = before.is_none();
    if let Some(b) = before {
        dom.nodes[el].children.insert(0, b);
        letter_ok = false;
    }
    for c in kids {
        walk(dom, st, c);
    }
    if let Some(a) = make_pseudo(dom, st, el, PseudoKind::After) {
        dom.nodes[el].children.push(a);
    }
    if st.has_first_letter && letter_ok {
        first_letter(dom, st, el);
    }
    // counters scoped to this element's children end here
    for list in st.counters.values_mut() {
        while list.last().is_some_and(|l| l.1 == el) {
            list.pop();
        }
    }
}

fn new_node(dom: &mut Dom, parent: NodeId, kind: NodeKind) -> NodeId {
    let id = dom.nodes.len();
    dom.nodes.push(Node { kind, parent: Some(parent), children: vec![] });
    id
}

fn make_pseudo(dom: &mut Dom, st: &mut St, el: NodeId, pk: PseudoKind) -> Option<NodeId> {
    let content = prop(dom, st, el, Some(pk), "content")?;
    // Counter effects of the pseudo-element happen even before its content is evaluated.
    let lc = content.trim().to_ascii_lowercase();
    if lc == "none" || lc == "normal" {
        return None;
    }
    apply_counters(dom, st, el, Some(pk));
    let text = eval_content(dom, st, el, &content);
    let id = new_node(dom, el, NodeKind::Element { tag: pk.tag().to_string(), attrs: HashMap::new() });
    if !text.is_empty() {
        let t = new_node(dom, id, NodeKind::Text(text));
        dom.nodes[id].children.push(t);
    }
    Some(id)
}

fn first_letter(dom: &mut Dom, st: &St, el: NodeId) {
    if !st.sheet.rules.iter().any(|r| r.selector.pseudo == Some(PseudoKind::FirstLetter) && matches_selector(&r.selector, dom, el)) {
        return;
    }
    let kids = dom.nodes[el].children.clone();
    for (pos, &c) in kids.iter().enumerate() {
        match &dom.nodes[c].kind {
            NodeKind::Text(t) if t.trim().is_empty() => continue,
            NodeKind::Text(t) => {
                let lead = t.len() - t.trim_start().len();
                let body = &t[lead..];
                let mut n = 0;
                let mut seen_letter = false;
                for ch in body.chars() {
                    if ch.is_alphanumeric() {
                        if seen_letter {
                            break;
                        }
                        seen_letter = true;
                        n += ch.len_utf8();
                    } else if !seen_letter && !ch.is_whitespace() {
                        n += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if n == 0 {
                    return;
                }
                let letters = body[..n].to_string();
                let rest = format!("{}{}", &t[..lead], &body[n..]);
                let fl = new_node(dom, el, NodeKind::Element { tag: PseudoKind::FirstLetter.tag().to_string(), attrs: HashMap::new() });
                let lt = new_node(dom, fl, NodeKind::Text(letters));
                dom.nodes[fl].children.push(lt);
                dom.nodes[c].kind = NodeKind::Text(rest);
                dom.nodes[el].children.insert(pos, fl);
                return;
            }
            _ => return,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// content evaluation
// ---------------------------------------------------------------------------------------------

fn unescape_css_string(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '\\' {
            out.push(c[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= c.len() {
            break;
        }
        if c[i].is_ascii_hexdigit() {
            let mut j = i;
            while j < c.len() && j < i + 6 && c[j].is_ascii_hexdigit() {
                j += 1;
            }
            let cp = u32::from_str_radix(&c[i..j].iter().collect::<String>(), 16).unwrap_or(0xFFFD);
            out.push(char::from_u32(cp).filter(|&x| x != '\0').unwrap_or('\u{FFFD}'));
            i = j;
            if i < c.len() && c[i].is_whitespace() {
                i += 1;
            }
        } else if c[i] == '\n' {
            i += 1;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn quotes_for(dom: &Dom, st: &St, el: NodeId) -> Vec<(String, String)> {
    let mut cur = Some(el);
    while let Some(e) = cur {
        if let Some(v) = prop(dom, st, e, None, "quotes") {
            let lv = v.trim().to_ascii_lowercase();
            if lv == "none" {
                return vec![];
            }
            let strs: Vec<String> = tokens(&v).into_iter().filter_map(|t| if let Tok::Str(s) = t { Some(s) } else { None }).collect();
            return strs.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), c[1].clone())).collect();
        }
        cur = dom.nodes[e].parent;
    }
    vec![("\u{201C}".into(), "\u{201D}".into()), ("\u{2018}".into(), "\u{2019}".into())]
}

enum Tok {
    Str(String),
    Word(String),
    Func(String, String),
}

fn tokens(v: &str) -> Vec<Tok> {
    let c: Vec<char> = v.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '"' || ch == '\'' {
            let mut j = i + 1;
            while j < c.len() && c[j] != ch {
                if c[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            let end = j.min(c.len());
            out.push(Tok::Str(unescape_css_string(&c[i + 1..end].iter().collect::<String>())));
            i = end + 1;
        } else if ch == '/' {
            break; // alt text after `/`
        } else {
            let mut j = i;
            while j < c.len() && !c[j].is_whitespace() && c[j] != '(' && c[j] != '"' && c[j] != '\'' {
                j += 1;
            }
            let name: String = c[i..j].iter().collect();
            if j < c.len() && c[j] == '(' {
                let mut depth = 0;
                let mut k = j;
                while k < c.len() {
                    if c[k] == '(' {
                        depth += 1;
                    } else if c[k] == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k += 1;
                }
                let k = k.min(c.len());
                out.push(Tok::Func(name.to_ascii_lowercase(), c[j + 1..k].iter().collect()));
                i = k + 1;
            } else {
                out.push(Tok::Word(name.to_ascii_lowercase()));
                i = j.max(i + 1);
            }
        }
    }
    out
}

fn eval_content(dom: &Dom, st: &mut St, el: NodeId, value: &str) -> String {
    let mut out = String::new();
    for t in tokens(value) {
        match t {
            Tok::Str(s) => out.push_str(&s),
            Tok::Word(w) => match w.as_str() {
                "open-quote" => {
                    let q = quotes_for(dom, st, el);
                    if let Some(p) = q.get(st.quote_depth.min(q.len().saturating_sub(1))) {
                        out.push_str(&p.0);
                    }
                    st.quote_depth += 1;
                }
                "close-quote" => {
                    st.quote_depth = st.quote_depth.saturating_sub(1);
                    let q = quotes_for(dom, st, el);
                    if let Some(p) = q.get(st.quote_depth.min(q.len().saturating_sub(1))) {
                        out.push_str(&p.1);
                    }
                }
                "no-open-quote" => st.quote_depth += 1,
                "no-close-quote" => st.quote_depth = st.quote_depth.saturating_sub(1),
                _ => {}
            },
            Tok::Func(f, arg) => {
                let parts: Vec<String> = split_top(&arg, ',').iter().map(|s| s.trim().to_string()).collect();
                match f.as_str() {
                    "attr" => {
                        let n = parts[0].split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                        out.push_str(dom.attr(el, &n).unwrap_or(""));
                    }
                    "counter" => {
                        let v = st.counters.get(&parts[0]).and_then(|l| l.last()).map(|l| l.0).unwrap_or(0);
                        out.push_str(&format_counter(v, parts.get(1).map(|s| s.as_str()).unwrap_or("decimal")));
                    }
                    "counters" => {
                        let sep = parts.get(1).and_then(|s| tokens(s).into_iter().next()).and_then(|t| if let Tok::Str(s) = t { Some(s) } else { None }).unwrap_or_default();
                        let style = parts.get(2).map(|s| s.as_str()).unwrap_or("decimal");
                        let vals: Vec<String> = match st.counters.get(&parts[0]) {
                            Some(l) if !l.is_empty() => l.iter().map(|x| format_counter(x.0, style)).collect(),
                            _ => vec![format_counter(0, style)],
                        };
                        out.push_str(&vals.join(&sep));
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

fn alpha(mut n: i32, upper: bool) -> String {
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    s.reverse();
    let r: String = s.into_iter().collect();
    if upper { r.to_uppercase() } else { r }
}

fn roman(mut n: i32, upper: bool) -> String {
    let t = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut r = String::new();
    for (v, s) in t {
        while n >= v {
            r.push_str(s);
            n -= v;
        }
    }
    if upper { r.to_uppercase() } else { r }
}

pub fn format_counter(v: i32, style: &str) -> String {
    match style.trim().to_ascii_lowercase().as_str() {
        "none" => String::new(),
        "disc" => "\u{2022}".into(),
        "circle" => "\u{25E6}".into(),
        "square" => "\u{25AA}".into(),
        "decimal-leading-zero" => if v.abs() < 10 { format!("{}0{}", if v < 0 { "-" } else { "" }, v.abs()) } else { v.to_string() },
        "lower-alpha" | "lower-latin" if v > 0 => alpha(v, false),
        "upper-alpha" | "upper-latin" if v > 0 => alpha(v, true),
        "lower-roman" if v > 0 && v < 4000 => roman(v, false),
        "upper-roman" if v > 0 && v < 4000 => roman(v, true),
        "lower-greek" if (1..=24).contains(&v) => ["α","β","γ","δ","ε","ζ","η","θ","ι","κ","λ","μ","ν","ξ","ο","π","ρ","σ","τ","υ","φ","χ","ψ","ω"][(v - 1) as usize].to_string(),
        _ => v.to_string(),
    }
}

/// selectors: the `html` element's background colour paints the whole canvas (CSS background propagation).
pub fn canvas_background(dom: &Dom, styles: &[Option<std::rc::Rc<crate::style::Style>>]) -> Option<crate::css::Rgba> {
    let id = dom.nodes[0].children.iter().copied().find(|&c| dom.tag(c) == Some("html"))?;
    let c = styles[id].as_ref()?.background_color;
    (c.a > 0.0).then_some(c)
}
