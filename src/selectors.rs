//! Extended selector support: attribute operators, structural / form / logical pseudo-classes and
//! pseudo-element recognition. Hooked into `css::parse_selector` and `css::selector_matches`.

use crate::css::{parse_selector, Combinator, Compound, Selector};
use crate::html::{Dom, NodeId, NodeKind};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PseudoKind {
    Before,
    After,
    FirstLetter,
}

impl PseudoKind {
    pub fn tag(self) -> &'static str {
        match self {
            PseudoKind::Before => "::before",
            PseudoKind::After => "::after",
            PseudoKind::FirstLetter => "::first-letter",
        }
    }
}

/// Synthetic nodes created for pseudo-elements carry tags starting with `::`.
pub fn is_synthetic(tag: &str) -> bool {
    tag.starts_with("::")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AttrOp {
    Exists,
    Eq,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Substr,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flag {
    Checked,
    Disabled,
    Enabled,
    Required,
    Optional,
    ReadOnly,
    ReadWrite,
    PlaceholderShown,
    Default,
    AnyLink,
    Empty,
    Root,
    OnlyChild,
    OnlyOfType,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Simple {
    Attr { name: String, op: AttrOp, val: String, ci: bool },
    Not(Vec<Selector>),
    Is(Vec<Selector>),
    Has(Vec<(Combinator, Selector)>),
    Nth { a: i32, b: i32, last: bool, of_type: bool, of: Option<Vec<Selector>> },
    Flag(Flag),
}

pub fn parse_attr(inner: &str) -> Option<Simple> {
    let inner = inner.trim();
    let pos = inner.find(|c| matches!(c, '=' | '~' | '|' | '^' | '$' | '*'));
    let Some(p) = pos else {
        return Some(Simple::Attr { name: inner.to_ascii_lowercase(), op: AttrOp::Exists, val: String::new(), ci: false });
    };
    let name = inner[..p].trim().to_ascii_lowercase();
    let rest = &inner[p..];
    let (op, rest) = if let Some(r) = rest.strip_prefix('=') {
        (AttrOp::Eq, r)
    } else {
        let op = match rest.as_bytes()[0] {
            b'~' => AttrOp::Includes,
            b'|' => AttrOp::Dash,
            b'^' => AttrOp::Prefix,
            b'$' => AttrOp::Suffix,
            _ => AttrOp::Substr,
        };
        (op, rest[1..].strip_prefix('=')?)
    };
    let rest = rest.trim();
    let (val, flags) = if rest.starts_with('"') || rest.starts_with('\'') {
        let q = rest.chars().next().unwrap();
        let end = rest[1..].find(q)? + 1;
        (rest[1..end].to_string(), rest[end + 1..].trim())
    } else {
        match rest.split_once(char::is_whitespace) {
            Some((v, f)) => (v.to_string(), f.trim()),
            None => (rest.to_string(), ""),
        }
    };
    let ci = flags.eq_ignore_ascii_case("i");
    Some(Simple::Attr { name, op, val, ci })
}

fn parse_list(s: &str) -> Vec<Selector> {
    crate::css::split_top(s, ',').into_iter().filter_map(parse_selector).collect()
}

fn parse_nth(s: &str) -> Option<(i32, i32)> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    match s.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    if let Some(p) = s.find('n') {
        let a = match &s[..p] {
            "" | "+" => 1,
            "-" => -1,
            t => t.parse().ok()?,
        };
        let b = if s[p + 1..].is_empty() { 0 } else { s[p + 1..].parse().ok()? };
        Some((a, b))
    } else {
        Some((0, s.parse().ok()?))
    }
}

/// Handles a `:`-prefixed piece starting at `chars[*i]`. Returns false when the selector must be dropped
/// (unsupported or never-matching). Advances `*i` and adds specificity into `spec`.
pub fn parse_colon(chars: &[char], i: &mut usize, c: &mut Compound, spec: &mut u32, pseudo: &mut Option<PseudoKind>) -> bool {
    let double = chars.get(*i + 1) == Some(&':');
    let s0 = *i + if double { 2 } else { 1 };
    let mut j = s0;
    while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '-' || chars[j] == '_') {
        j += 1;
    }
    let name: String = chars[s0..j].iter().collect::<String>().to_ascii_lowercase();
    // functional argument
    let mut arg: Option<String> = None;
    if j < chars.len() && chars[j] == '(' {
        let mut depth = 0;
        let mut k = j;
        let mut end = None;
        while k < chars.len() {
            match chars[k] {
                '(' => depth += 1,
                ')' => {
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
        let Some(end) = end else { return false };
        arg = Some(chars[j + 1..end].iter().collect());
        j = end + 1;
    }
    *i = j;
    // pseudo-elements (also legacy single-colon forms)
    let pe = match name.as_str() {
        "before" => Some(PseudoKind::Before),
        "after" => Some(PseudoKind::After),
        "first-letter" => Some(PseudoKind::FirstLetter),
        _ => None,
    };
    if let Some(k) = pe {
        if arg.is_some() {
            return false;
        }
        *pseudo = Some(k);
        *spec += 1;
        return true;
    }
    if double {
        return false; // ::marker, ::selection, ::placeholder, ::first-line ...: not rendered
    }
    let flag = |c: &mut Compound, f: Flag| {
        c.extra.push(Simple::Flag(f));
        true
    };
    let nth = |c: &mut Compound, a: i32, b: i32, last: bool, of_type: bool| {
        c.extra.push(Simple::Nth { a, b, last, of_type, of: None });
        true
    };
    match (name.as_str(), arg) {
        ("first-child", None) => { *spec += 10; nth(c, 0, 1, false, false) }
        ("last-child", None) => { *spec += 10; nth(c, 0, 1, true, false) }
        ("first-of-type", None) => { *spec += 10; nth(c, 0, 1, false, true) }
        ("last-of-type", None) => { *spec += 10; nth(c, 0, 1, true, true) }
        ("only-child", None) => { *spec += 10; flag(c, Flag::OnlyChild) }
        ("only-of-type", None) => { *spec += 10; flag(c, Flag::OnlyOfType) }
        ("empty", None) => { *spec += 10; flag(c, Flag::Empty) }
        ("root", None) | ("scope", None) => { *spec += 10; flag(c, Flag::Root) }
        ("checked", None) => { *spec += 10; flag(c, Flag::Checked) }
        ("disabled", None) => { *spec += 10; flag(c, Flag::Disabled) }
        ("enabled", None) => { *spec += 10; flag(c, Flag::Enabled) }
        ("required", None) => { *spec += 10; flag(c, Flag::Required) }
        ("optional", None) => { *spec += 10; flag(c, Flag::Optional) }
        ("read-only", None) => { *spec += 10; flag(c, Flag::ReadOnly) }
        ("read-write", None) => { *spec += 10; flag(c, Flag::ReadWrite) }
        ("placeholder-shown", None) => { *spec += 10; flag(c, Flag::PlaceholderShown) }
        ("default", None) => { *spec += 10; flag(c, Flag::Default) }
        ("link", None) | ("any-link", None) => { *spec += 10; flag(c, Flag::AnyLink) }
        ("defined", None) => { *spec += 10; true }
        (n @ ("nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type"), Some(a)) => {
            let of_type = n.ends_with("of-type");
            let (nth_s, of) = match a.find(" of ") {
                Some(p) if !of_type => (a[..p].to_string(), Some(parse_list(&a[p + 4..]))),
                _ => (a.clone(), None),
            };
            let Some((x, y)) = parse_nth(&nth_s) else { return false };
            *spec += 10 + of.as_ref().map(|l| l.iter().map(|s| s.specificity).max().unwrap_or(0)).unwrap_or(0);
            c.extra.push(Simple::Nth { a: x, b: y, last: n.contains("last"), of_type, of });
            true
        }
        ("not", Some(a)) => {
            let l = parse_list(&a);
            *spec += l.iter().map(|s| s.specificity).max().unwrap_or(0);
            c.extra.push(Simple::Not(l));
            true
        }
        ("is", Some(a)) | ("matches", Some(a)) | ("-webkit-any", Some(a)) => {
            let l = parse_list(&a);
            *spec += l.iter().map(|s| s.specificity).max().unwrap_or(0);
            c.extra.push(Simple::Is(l));
            true
        }
        ("where", Some(a)) => {
            c.extra.push(Simple::Is(parse_list(&a)));
            true
        }
        ("has", Some(a)) => {
            let mut v = Vec::new();
            for part in crate::css::split_top(&a, ',') {
                let t = part.trim();
                let (comb, rest) = match t.chars().next() {
                    Some('>') => (Combinator::Child, &t[1..]),
                    Some('+') => (Combinator::Adjacent, &t[1..]),
                    Some('~') => (Combinator::Sibling, &t[1..]),
                    _ => (Combinator::Descendant, t),
                };
                if let Some(s) = parse_selector(rest) {
                    v.push((comb, s));
                }
            }
            *spec += v.iter().map(|(_, s)| s.specificity).max().unwrap_or(0);
            c.extra.push(Simple::Has(v));
            true
        }
        // css-extra: :lang() / :dir()
        #[cfg(feature = "css-extra")]
        ("lang" | "dir", Some(a)) => crate::cssx::lang_dir(&name, &a, c, spec),
        // user-state / unsupported pseudo-classes never match here
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------------------------

fn is_el(dom: &Dom, id: NodeId) -> bool {
    matches!(&dom.nodes[id].kind, NodeKind::Element { tag, .. } if !is_synthetic(tag))
}

fn real_children(dom: &Dom, p: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    dom.nodes[p].children.iter().copied().filter(move |&c| is_el(dom, c))
}

fn attr<'a>(dom: &'a Dom, id: NodeId, n: &str) -> Option<&'a str> {
    dom.attr(id, n)
}

fn input_type(dom: &Dom, id: NodeId) -> String {
    attr(dom, id, "type").unwrap_or("text").to_ascii_lowercase()
}

fn flag_matches(f: Flag, dom: &Dom, id: NodeId) -> bool {
    let tag = dom.tag(id).unwrap_or("");
    let has = |n: &str| attr(dom, id, n).is_some();
    let form = matches!(tag, "input" | "button" | "select" | "textarea" | "fieldset" | "optgroup" | "option");
    let text_input = tag == "textarea"
        || (tag == "input" && !matches!(input_type(dom, id).as_str(), "checkbox" | "radio" | "button" | "submit" | "reset" | "image" | "file" | "color" | "range" | "hidden"));
    match f {
        Flag::Checked => (tag == "input" && matches!(input_type(dom, id).as_str(), "checkbox" | "radio") && has("checked")) || (tag == "option" && has("selected")),
        Flag::Disabled => form && has("disabled"),
        Flag::Enabled => form && !has("disabled"),
        Flag::Required => matches!(tag, "input" | "select" | "textarea") && has("required"),
        Flag::Optional => matches!(tag, "input" | "select" | "textarea") && !has("required"),
        Flag::ReadWrite => text_input && !has("readonly") && !has("disabled"),
        Flag::ReadOnly => !(text_input && !has("readonly") && !has("disabled")),
        Flag::PlaceholderShown => {
            has("placeholder")
                && match tag {
                    "input" => text_input && attr(dom, id, "value").is_none_or(|v| v.is_empty()),
                    "textarea" => dom.text_content(id).is_empty(),
                    _ => false,
                }
        }
        Flag::Default => (tag == "input" && matches!(input_type(dom, id).as_str(), "checkbox" | "radio") && has("checked")) || (tag == "option" && has("selected")),
        Flag::AnyLink => matches!(tag, "a" | "area") && has("href"),
        Flag::Empty => dom.nodes[id].children.iter().all(|&c| match &dom.nodes[c].kind {
            NodeKind::Text(t) => t.is_empty(),
            NodeKind::Element { tag, .. } => is_synthetic(tag),
            _ => true,
        }),
        Flag::Root => match dom.nodes[id].parent {
            Some(0) => tag == "html" || !dom.nodes[0].children.iter().any(|&c| dom.tag(c) == Some("html")),
            _ => false,
        },
        Flag::OnlyChild => dom.nodes[id].parent.is_some_and(|p| real_children(dom, p).count() == 1),
        Flag::OnlyOfType => dom.nodes[id].parent.is_some_and(|p| real_children(dom, p).filter(|&c| dom.tag(c) == Some(tag)).count() == 1),
    }
}

fn nth_matches(dom: &Dom, id: NodeId, a: i32, b: i32, last: bool, of_type: bool, of: &Option<Vec<Selector>>) -> bool {
    let Some(p) = dom.nodes[id].parent else { return false };
    let tag = dom.tag(id);
    let counts = |c: NodeId| -> bool {
        if of_type && dom.tag(c) != tag {
            return false;
        }
        if let Some(l) = of {
            return l.iter().any(|s| matches_selector(s, dom, c));
        }
        true
    };
    if !counts(id) {
        return false;
    }
    let sibs: Vec<NodeId> = real_children(dom, p).collect();
    let pos = sibs.iter().position(|&s| s == id).unwrap();
    let idx = if last { sibs[pos + 1..].iter().filter(|&&s| counts(s)).count() } else { sibs[..pos].iter().filter(|&&s| counts(s)).count() } as i32 + 1;
    if a == 0 {
        idx == b
    } else {
        let d = idx - b;
        d % a == 0 && d / a >= 0
    }
}

fn simple_matches(s: &Simple, dom: &Dom, id: NodeId) -> bool {
    match s {
        Simple::Attr { name, op, val, ci } => {
            let Some(have) = attr(dom, id, name) else { return false };
            if *op == AttrOp::Exists {
                return true;
            }
            let (h, v) = if *ci { (have.to_ascii_lowercase(), val.to_ascii_lowercase()) } else { (have.to_string(), val.clone()) };
            match op {
                AttrOp::Exists => true,
                AttrOp::Eq => h == v,
                AttrOp::Includes => !v.is_empty() && !v.contains(char::is_whitespace) && h.split_whitespace().any(|x| x == v),
                AttrOp::Dash => h == v || h.strip_prefix(&v).is_some_and(|r| r.starts_with('-')),
                AttrOp::Prefix => !v.is_empty() && h.starts_with(&v),
                AttrOp::Suffix => !v.is_empty() && h.ends_with(&v),
                AttrOp::Substr => !v.is_empty() && h.contains(&v),
            }
        }
        Simple::Not(l) => !l.iter().any(|s| matches_selector(s, dom, id)),
        Simple::Is(l) => l.iter().any(|s| matches_selector(s, dom, id)),
        Simple::Nth { a, b, last, of_type, of } => nth_matches(dom, id, *a, *b, *last, *of_type, of),
        Simple::Flag(f) => flag_matches(*f, dom, id),
        Simple::Has(l) => l.iter().any(|(comb, sel)| has_match(*comb, sel, dom, id)),
    }
}

fn subtree(dom: &Dom, id: NodeId, out: &mut Vec<NodeId>) {
    for &c in &dom.nodes[id].children {
        if is_el(dom, c) {
            out.push(c);
            subtree(dom, c, out);
        }
    }
}

fn has_match(comb: Combinator, sel: &Selector, dom: &Dom, el: NodeId) -> bool {
    let mut cands = Vec::new();
    match comb {
        Combinator::Descendant | Combinator::Child => subtree(dom, el, &mut cands),
        Combinator::Adjacent | Combinator::Sibling => {
            if let Some(p) = dom.nodes[el].parent {
                let sibs: Vec<NodeId> = real_children(dom, p).collect();
                if let Some(pos) = sibs.iter().position(|&s| s == el) {
                    for &s in &sibs[pos + 1..] {
                        cands.push(s);
                        subtree(dom, s, &mut cands);
                    }
                }
            }
        }
    }
    cands.into_iter().any(|d| match_parts(&sel.parts, sel.parts.len() - 1, dom, d, Some((el, comb))))
}

fn compound_ok(c: &Compound, dom: &Dom, id: NodeId) -> bool {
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
    c.extra.iter().all(|s| simple_matches(s, dom, id))
}

fn prev_real(dom: &Dom, id: NodeId) -> Option<NodeId> {
    dom.prev_element(id)
}

/// `scope`: for `:has()` the anchor element and the relation the leftmost compound must have to it.
fn match_parts(parts: &[(Combinator, Compound)], idx: usize, dom: &Dom, id: NodeId, scope: Option<(NodeId, Combinator)>) -> bool {
    if !compound_ok(&parts[idx].1, dom, id) {
        return false;
    }
    if idx == 0 {
        return match scope {
            None => true,
            Some((s, comb)) => match comb {
                Combinator::Child => dom.nodes[id].parent == Some(s),
                Combinator::Descendant => {
                    let mut cur = dom.nodes[id].parent;
                    while let Some(p) = cur {
                        if p == s {
                            return true;
                        }
                        cur = dom.nodes[p].parent;
                    }
                    false
                }
                Combinator::Adjacent => prev_real(dom, id) == Some(s),
                Combinator::Sibling => {
                    let mut cur = prev_real(dom, id);
                    while let Some(p) = cur {
                        if p == s {
                            return true;
                        }
                        cur = prev_real(dom, p);
                    }
                    false
                }
            },
        };
    }
    match parts[idx].0 {
        Combinator::Child => dom.nodes[id].parent.is_some_and(|p| match_parts(parts, idx - 1, dom, p, scope)),
        Combinator::Descendant => {
            let mut cur = dom.nodes[id].parent;
            while let Some(p) = cur {
                if match_parts(parts, idx - 1, dom, p, scope) {
                    return true;
                }
                cur = dom.nodes[p].parent;
            }
            false
        }
        Combinator::Adjacent => prev_real(dom, id).is_some_and(|p| match_parts(parts, idx - 1, dom, p, scope)),
        Combinator::Sibling => {
            let mut cur = prev_real(dom, id);
            while let Some(p) = cur {
                if match_parts(parts, idx - 1, dom, p, scope) {
                    return true;
                }
                cur = prev_real(dom, p);
            }
            false
        }
    }
}

/// Matches the selector's compound chain against `id`, ignoring any pseudo-element part.
pub fn matches_selector(sel: &Selector, dom: &Dom, id: NodeId) -> bool {
    match_parts(&sel.parts, sel.parts.len() - 1, dom, id, None)
}

/// Entry point used by `css::selector_matches`.
pub fn selector_matches(sel: &Selector, dom: &Dom, id: NodeId) -> bool {
    let tag = dom.tag(id).unwrap_or("");
    if is_synthetic(tag) {
        return match sel.pseudo {
            Some(k) if k.tag() == tag => dom.nodes[id].parent.is_some_and(|p| matches_selector(sel, dom, p)),
            _ => false,
        };
    }
    sel.pseudo.is_none() && matches_selector(sel, dom, id)
}
