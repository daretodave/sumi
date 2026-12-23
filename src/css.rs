//! CSS value primitives, declaration parsing and a small stylesheet/selector engine.

use crate::html::{Dom, NodeId, NodeKind};
use std::rc::Rc;

// ---------------------------------------------------------------------------------------------
// Primitive values
// ---------------------------------------------------------------------------------------------

/// Straight (non-premultiplied) RGBA, each channel 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    pub fn with_alpha_mul(self, k: f32) -> Rgba {
        Rgba { a: (self.a * k).clamp(0.0, 1.0), ..self }
    }

    pub fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba(self.r.clamp(0.0, 1.0), self.g.clamp(0.0, 1.0), self.b.clamp(0.0, 1.0), self.a.clamp(0.0, 1.0))
            .unwrap_or(tiny_skia::Color::TRANSPARENT)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Len {
    Auto,
    Px(f32),
    Pct(f32),
}

impl Len {
    pub fn resolve(self, basis: f32) -> Option<f32> {
        match self {
            Len::Auto => None,
            Len::Px(p) => Some(p),
            Len::Pct(p) => Some(basis * p / 100.0),
        }
    }
}

/// Context needed to resolve relative units.
#[derive(Clone, Copy, Debug)]
pub struct LenCtx {
    pub font_size: f32,
    pub root_font_size: f32,
    pub vw: f32,
    pub vh: f32,
}

pub fn parse_number(s: &str) -> Option<f32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Parses `<length>|<percentage>|auto`.
pub fn parse_len(s: &str, ctx: &LenCtx) -> Option<Len> {
    let s = s.trim().to_ascii_lowercase();
    if s == "auto" {
        return Some(Len::Auto);
    }
    if s == "0" {
        return Some(Len::Px(0.0));
    }
    if let Some(n) = s.strip_suffix('%') {
        return parse_number(n).map(Len::Pct);
    }
    parse_px(&s, ctx).map(Len::Px)
}

/// Parses an absolute/relative length (no percentages) to px.
pub fn parse_px(s: &str, ctx: &LenCtx) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    if s == "0" {
        return Some(0.0);
    }
    const UNITS: &[(&str, f32)] = &[
        ("px", 1.0),
        ("rem", f32::NAN),
        ("em", f32::NAN),
        ("vmin", f32::NAN),
        ("vmax", f32::NAN),
        ("vw", f32::NAN),
        ("vh", f32::NAN),
        ("pt", 96.0 / 72.0),
        ("pc", 16.0),
        ("cm", 96.0 / 2.54),
        ("mm", 96.0 / 25.4),
        ("in", 96.0),
        ("q", 96.0 / 101.6),
    ];
    for (u, k) in UNITS {
        if let Some(n) = s.strip_suffix(u) {
            let v = parse_number(n)?;
            return Some(match *u {
                "rem" => v * ctx.root_font_size,
                "em" => v * ctx.font_size,
                "vw" => v * ctx.vw / 100.0,
                "vh" => v * ctx.vh / 100.0,
                "vmin" => v * ctx.vw.min(ctx.vh) / 100.0,
                "vmax" => v * ctx.vw.max(ctx.vh) / 100.0,
                _ => v * k,
            });
        }
    }
    None
}

pub fn parse_angle(s: &str) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix("deg") {
        return parse_number(n).map(f32::to_radians);
    }
    if let Some(n) = s.strip_suffix("grad") {
        return parse_number(n).map(|v| v * std::f32::consts::PI / 200.0);
    }
    if let Some(n) = s.strip_suffix("rad") {
        return parse_number(n);
    }
    if let Some(n) = s.strip_suffix("turn") {
        return parse_number(n).map(|v| v * std::f32::consts::TAU);
    }
    if s == "0" {
        return Some(0.0);
    }
    None
}

/// Parses a CSS color. `currentcolor` resolves to `current`.
pub fn parse_color(s: &str, current: Rgba) -> Option<Rgba> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("currentcolor") {
        return Some(current);
    }
    if t.eq_ignore_ascii_case("transparent") {
        return Some(Rgba::TRANSPARENT);
    }
    // values: color-mix(), color(), light-dark()
    if let Some(r) = crate::colors::parse_ext(t, current) {
        return r;
    }
    let c: csscolorparser::Color = csscolorparser::parse(t).ok()?;
    Some(Rgba { r: c.r, g: c.g, b: c.b, a: c.a })
}

// ---------------------------------------------------------------------------------------------
// Tokenizing helpers
// ---------------------------------------------------------------------------------------------

pub fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        out.push_str(&rest[..p]);
        match rest[p + 2..].find("*/") {
            Some(e) => rest = &rest[p + 2 + e + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Splits on `sep` at paren/quote depth zero. Empty pieces are dropped when `sep` is whitespace.
pub fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth -= 1,
            c if depth <= 0 && (c == sep || (sep == ' ' && c.is_whitespace())) => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    if sep == ' ' {
        out.retain(|p| !p.is_empty());
    } else {
        for p in out.iter_mut() {
            *p = p.trim();
        }
    }
    out
}

/// If `s` is `name(args)`, returns (lowercased name, args).
pub fn split_function(s: &str) -> Option<(String, &str)> {
    let s = s.trim();
    let open = s.find('(')?;
    if !s.ends_with(')') {
        return None;
    }
    let name = s[..open].trim().to_ascii_lowercase();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some((name, &s[open + 1..s.len() - 1]))
}

// ---------------------------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub value: String,
    pub important: bool,
}

/// Parses `a:b; c:d !important`. Semicolons inside parens/quotes (e.g. `url(data:...;base64,...)`) are preserved.
pub fn parse_declarations(text: &str) -> Vec<Declaration> {
    let clean = strip_comments(text);
    let mut out = Vec::new();
    for decl in split_top(&clean, ';') {
        let Some(i) = decl.find(':') else { continue };
        let name = decl[..i].trim().to_ascii_lowercase();
        let mut value = decl[i + 1..].trim().to_string();
        if name.is_empty() || value.is_empty() {
            continue;
        }
        let mut important = false;
        let lower = value.to_ascii_lowercase();
        if let Some(p) = lower.rfind("!important") {
            if lower[p + 10..].trim().is_empty() {
                important = true;
                value = value[..p].trim().to_string();
            }
        }
        if !value.is_empty() {
            out.push(Declaration { name, value, important });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Selectors and stylesheets
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Combinator {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<(String, Option<String>)>,
    pub first_child: bool,
    pub last_child: bool,
    /// selectors: attribute operators, pseudo-classes (see selectors.rs).
    pub extra: Vec<crate::selectors::Simple>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    /// Left-to-right; the combinator of part `i` links part `i-1` to part `i` (ignored for `i == 0`).
    pub parts: Vec<(Combinator, Compound)>,
    pub specificity: u32,
    /// selectors: `::before` / `::after` / `::first-letter` target (the parts select the originating element).
    pub pseudo: Option<crate::selectors::PseudoKind>,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selector: Selector,
    pub decls: Rc<Vec<Declaration>>,
    pub order: usize,
}

#[derive(Debug, Default, Clone)] // svg: Clone
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

pub fn parse_selector(s: &str) -> Option<Selector> {
    let chars: Vec<char> = s.trim().chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut parts: Vec<(Combinator, Compound)> = Vec::new();
    let mut i = 0;
    let mut pending = Combinator::Descendant;
    let mut spec = 0u32;
    let mut pseudo: Option<crate::selectors::PseudoKind> = None;
    while i < chars.len() {
        // whitespace / combinators
        let mut saw_ws = false;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
            saw_ws = true;
        }
        let _ = saw_ws;
        if i >= chars.len() {
            break;
        }
        match chars[i] {
            '>' => {
                pending = Combinator::Child;
                i += 1;
                continue;
            }
            '+' => {
                pending = Combinator::Adjacent;
                i += 1;
                continue;
            }
            '~' => {
                pending = Combinator::Sibling;
                i += 1;
                continue;
            }
            _ => {}
        }
        let mut c = Compound::default();
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], '>' | '+' | '~') {
            match chars[i] {
                '*' => i += 1,
                '#' | '.' => {
                    let kind = chars[i];
                    i += 1;
                    let s0 = i;
                    while i < chars.len() && is_ident_char(chars[i]) {
                        i += 1;
                    }
                    if s0 == i {
                        return None;
                    }
                    let name: String = chars[s0..i].iter().collect();
                    if kind == '#' {
                        c.id = Some(name);
                        spec += 100;
                    } else {
                        c.classes.push(name);
                        spec += 10;
                    }
                }
                '[' => {
                    // selectors: full attribute operator support
                    let close = chars[i..].iter().position(|&ch| ch == ']')? + i;
                    let inner: String = chars[i + 1..close].iter().collect();
                    c.extra.push(crate::selectors::parse_attr(&inner)?);
                    spec += 10;
                    i = close + 1;
                }
                ':' => {
                    // selectors: pseudo-classes / pseudo-elements; unsupported or never-matching ones drop the rule.
                    if !crate::selectors::parse_colon(&chars, &mut i, &mut c, &mut spec, &mut pseudo) {
                        return None;
                    }
                }
                ch if is_ident_char(ch) => {
                    if i != start {
                        return None;
                    }
                    let s0 = i;
                    while i < chars.len() && is_ident_char(chars[i]) {
                        i += 1;
                    }
                    c.tag = Some(chars[s0..i].iter().collect::<String>().to_ascii_lowercase());
                    spec += 1;
                }
                _ => return None,
            }
        }
        if i == start {
            return None;
        }
        parts.push((if parts.is_empty() { Combinator::Descendant } else { pending }, c));
        pending = Combinator::Descendant;
    }
    if parts.is_empty() {
        return None;
    }
    Some(Selector { parts, specificity: spec, pseudo })
}

pub fn parse_stylesheet(css: &str) -> Stylesheet {
    let css = strip_comments(css);
    let mut sheet = Stylesheet::default();
    let mut order = 0;
    parse_into(&css, &mut sheet, &mut order);
    sheet
}

/// Parses comment-free CSS text, appending rules to `sheet` (also used for at-rule bodies).
pub fn parse_into(css: &str, sheet: &mut Stylesheet, order: &mut usize) {
    let b = css.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] == b'@' {
            // css-extra: @property / @scope / @import data:
            #[cfg(feature = "css-extra")]
            if let Some(n) = crate::cssx::try_at(css, i, sheet, order) {
                i = n;
                continue;
            }
            // atrules: @media/@supports/@layer/@container
            if let Some(n) = crate::atrules::try_parse(css, i, sheet, order) {
                i = n;
                continue;
            }
            // css-animation: @keyframes
            #[cfg(feature = "css-animation")]
            if let Some(n) = crate::cssanim::try_keyframes(css, i) {
                i = n;
                continue;
            }
            // Skip the at-rule: either `...;` or a `{ ... }` block (balanced).
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b';' if depth == 0 => {
                        i += 1;
                        break;
                    }
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth <= 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            continue;
        }
        // css-extra: nested rules
        #[cfg(feature = "css-extra")]
        if let Some(n) = crate::cssx::try_rule(css, i, sheet, order) {
            i = n;
            continue;
        }
        let Some(open) = css[i..].find('{') else { break };
        let prelude = &css[i..i + open];
        let body_start = i + open + 1;
        let Some(close) = css[body_start..].find('}') else {
            // Unterminated final block: be forgiving.
            add_rule(sheet, prelude, &css[body_start..], order);
            break;
        };
        add_rule(sheet, prelude, &css[body_start..body_start + close], order);
        i = body_start + close + 1;
    }
}

fn add_rule(sheet: &mut Stylesheet, prelude: &str, body: &str, order: &mut usize) {
    let decls = Rc::new(parse_declarations(body));
    if decls.is_empty() {
        return;
    }
    for sel in split_top(prelude, ',') {
        if let Some(selector) = parse_selector(sel) {
            sheet.rules.push(Rule { selector, decls: decls.clone(), order: *order });
            *order += 1;
        }
    }
}

#[allow(dead_code)]
fn compound_matches(c: &Compound, dom: &Dom, id: NodeId) -> bool {
    let NodeKind::Element { tag, attrs } = &dom.nodes[id].kind else { return false };
    if let Some(t) = &c.tag {
        if t != tag {
            return false;
        }
    }
    if let Some(want) = &c.id {
        if attrs.get("id") != Some(want) {
            return false;
        }
    }
    if !c.classes.is_empty() {
        let cls = attrs.get("class").map(|s| s.as_str()).unwrap_or("");
        if !c.classes.iter().all(|k| cls.split_whitespace().any(|x| x == k)) {
            return false;
        }
    }
    for (n, v) in &c.attrs {
        match (attrs.get(n), v) {
            (None, _) => return false,
            (Some(have), Some(want)) if have != want => return false,
            _ => {}
        }
    }
    if c.first_child && !dom.is_first_element_child(id) {
        return false;
    }
    if c.last_child && !dom.is_last_element_child(id) {
        return false;
    }
    true
}

pub fn selector_matches(sel: &Selector, dom: &Dom, id: NodeId) -> bool {
    // selectors: extended matcher
    crate::selectors::selector_matches(sel, dom, id)
}

#[allow(dead_code)]
fn match_from(parts: &[(Combinator, Compound)], idx: usize, dom: &Dom, id: NodeId) -> bool {
    if !compound_matches(&parts[idx].1, dom, id) {
        return false;
    }
    if idx == 0 {
        return true;
    }
    match parts[idx].0 {
        Combinator::Child => dom.nodes[id].parent.is_some_and(|p| match_from(parts, idx - 1, dom, p)),
        Combinator::Descendant => {
            let mut cur = dom.nodes[id].parent;
            while let Some(p) = cur {
                if match_from(parts, idx - 1, dom, p) {
                    return true;
                }
                cur = dom.nodes[p].parent;
            }
            false
        }
        Combinator::Adjacent => dom.prev_element(id).is_some_and(|p| match_from(parts, idx - 1, dom, p)),
        Combinator::Sibling => {
            let mut cur = dom.prev_element(id);
            while let Some(p) = cur {
                if match_from(parts, idx - 1, dom, p) {
                    return true;
                }
                cur = dom.prev_element(p);
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 20.0, root_font_size: 16.0, vw: 1000.0, vh: 500.0 }
    }

    #[test]
    fn lengths() {
        assert_eq!(parse_len("12px", &ctx()), Some(Len::Px(12.0)));
        assert_eq!(parse_len("50%", &ctx()), Some(Len::Pct(50.0)));
        assert_eq!(parse_len("2em", &ctx()), Some(Len::Px(40.0)));
        assert_eq!(parse_len("1.5rem", &ctx()), Some(Len::Px(24.0)));
        assert_eq!(parse_len("10vw", &ctx()), Some(Len::Px(100.0)));
        assert_eq!(parse_len("auto", &ctx()), Some(Len::Auto));
        assert_eq!(parse_len("0", &ctx()), Some(Len::Px(0.0)));
        assert_eq!(parse_len("banana", &ctx()), None);
    }

    #[test]
    fn colors() {
        let c = parse_color("#ff0000", Rgba::BLACK).unwrap();
        assert_eq!((c.r, c.g, c.b, c.a), (1.0, 0.0, 0.0, 1.0));
        let c = parse_color("rgba(0, 128, 255, 0.5)", Rgba::BLACK).unwrap();
        assert!((c.a - 0.5).abs() < 1e-3 && (c.g - 128.0 / 255.0).abs() < 1e-3);
        let c = parse_color("hsl(120, 100%, 50%)", Rgba::BLACK).unwrap();
        assert!((c.g - 1.0).abs() < 1e-3 && c.r < 1e-3);
        assert_eq!(parse_color("transparent", Rgba::BLACK).unwrap().a, 0.0);
        assert_eq!(parse_color("rebeccapurple", Rgba::BLACK).unwrap().b, 153.0 / 255.0);
        let cur = Rgba { r: 0.1, g: 0.2, b: 0.3, a: 1.0 };
        assert_eq!(parse_color("currentColor", cur), Some(cur));
        assert!(parse_color("nonsense", cur).is_none());
    }

    #[test]
    fn declarations_keep_data_uri_semicolons() {
        let d = parse_declarations("background:url(data:image/png;base64,AAA=) no-repeat; color: red !important; ;bad; /* c */ margin:0");
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].value, "url(data:image/png;base64,AAA=) no-repeat");
        assert!(d[1].important && d[1].value == "red");
        assert_eq!(d[2].name, "margin");
    }

    #[test]
    fn split_helpers() {
        assert_eq!(split_top("rgba(0,0,0,.5) 10px, red", ','), vec!["rgba(0,0,0,.5) 10px", "red"]);
        assert_eq!(split_top("a  b(c d) e", ' '), vec!["a", "b(c d)", "e"]);
        assert_eq!(split_function("linear-gradient(red, blue)"), Some(("linear-gradient".into(), "red, blue")));
    }

    #[test]
    fn selectors_and_specificity() {
        let s = parse_selector("div.a#b > p span").unwrap();
        assert_eq!(s.parts.len(), 3);
        assert_eq!(s.specificity, 1 + 10 + 100 + 1 + 1);
        assert!(parse_selector("a:hover").is_none());
        assert!(parse_selector("p::selection").is_none());
    }

    #[test]
    fn selector_matching() {
        let dom = html::parse("<div class='x y' id=a><p><span class=k>t</span></p><b>z</b></div>");
        let find = |tag: &str| (0..dom.nodes.len()).find(|&i| dom.tag(i) == Some(tag)).unwrap();
        let span = find("span");
        assert!(selector_matches(&parse_selector("div span").unwrap(), &dom, span));
        assert!(!selector_matches(&parse_selector("div > span").unwrap(), &dom, span));
        assert!(selector_matches(&parse_selector("p > .k").unwrap(), &dom, span));
        assert!(selector_matches(&parse_selector("#a.x p span.k").unwrap(), &dom, span));
        assert!(selector_matches(&parse_selector("p + b").unwrap(), &dom, find("b")));
        assert!(selector_matches(&parse_selector("b:last-child").unwrap(), &dom, find("b")));
        assert!(!selector_matches(&parse_selector("b:first-child").unwrap(), &dom, find("b")));
    }

    #[test]
    fn stylesheet_skips_at_rules() {
        let s = parse_stylesheet("@import 'x'; @media (min-width:1px){a{color:red}} .a, b>c {color:blue} @font-face{font-family:x}");
        assert_eq!(s.rules.len(), 3); // atrules: the true @media is now included
    }
}
