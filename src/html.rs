//! A small, forgiving HTML tokenizer + tree builder.
//!
//! Handles tags, quoted/unquoted/boolean attributes, void elements, comments,
//! doctype, raw-text elements (`style`/`script`) and character references.
//! It never fails: malformed input yields a best-effort tree.

use std::collections::HashMap;

pub type NodeId = usize;

#[derive(Debug, Clone)]
pub enum NodeKind {
    Document,
    Element { tag: String, attrs: HashMap<String, String> },
    Text(String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

/// Arena-allocated DOM. Node 0 is the document.
#[derive(Debug, Default)]
pub struct Dom {
    pub nodes: Vec<Node>,
}

impl Dom {
    pub fn tag(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Element { attrs, .. } => attrs.get(name).map(|s| s.as_str()),
            _ => None,
        }
    }

    fn push(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node { kind, parent: Some(parent), children: vec![] });
        self.nodes[parent].children.push(id);
        id
    }

    /// Concatenated text of all descendants.
    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.collect_text(id, &mut out);
        out
    }

    fn collect_text(&self, id: NodeId, out: &mut String) {
        match &self.nodes[id].kind {
            NodeKind::Text(t) => out.push_str(t),
            _ => {
                for &c in &self.nodes[id].children {
                    self.collect_text(c, out);
                }
            }
        }
    }

    /// Previous element sibling.
    pub fn prev_element(&self, id: NodeId) -> Option<NodeId> {
        let p = self.nodes[id].parent?;
        let sibs = &self.nodes[p].children;
        let pos = sibs.iter().position(|&s| s == id)?;
        sibs[..pos].iter().rev().copied().find(|&s| matches!(&self.nodes[s].kind, NodeKind::Element { tag, .. } if !tag.starts_with("::"))) // selectors: skip pseudo-element nodes
    }

    pub fn is_first_element_child(&self, id: NodeId) -> bool {
        self.prev_element(id).is_none()
    }

    pub fn is_last_element_child(&self, id: NodeId) -> bool {
        let Some(p) = self.nodes[id].parent else { return true };
        !self.nodes[p].children.iter().rev().take_while(|&&s| s != id).any(|&s| matches!(&self.nodes[s].kind, NodeKind::Element { tag, .. } if !tag.starts_with("::")))
    }
}

const VOID: &[&str] =
    &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

const BLOCK_CLOSES_P: &[&str] = &[
    "div", "p", "ul", "ol", "li", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "header", "footer",
    "main", "nav", "aside", "blockquote", "figure", "pre", "table", "hr",
];

/// Deepest nesting of elements. Like in Chrome, whatever is nested deeper becomes a sibling at this depth; without a limit a
/// few thousand open tags would exhaust the stack of every later pass.
const MAX_DEPTH: usize = 512;

pub fn parse(input: &str) -> Dom {
    let mut dom = Dom { nodes: vec![Node { kind: NodeKind::Document, parent: None, children: vec![] }] };
    let mut stack: Vec<NodeId> = vec![0];
    let b = input.as_bytes();
    let mut i = 0;
    let mut text_start = 0;

    macro_rules! flush_text {
        ($end:expr) => {
            if $end > text_start {
                let raw = &input[text_start..$end];
                let top = *stack.last().unwrap();
                dom.push(top, NodeKind::Text(decode_entities(raw)));
            }
        };
    }

    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &input[i..];
        // Comment
        if rest.starts_with("<!--") {
            flush_text!(i);
            i = match rest[4..].find("-->") {
                Some(p) => i + 4 + p + 3,
                None => b.len(),
            };
            text_start = i;
            continue;
        }
        // Doctype / processing instruction / CDATA-ish
        if rest.starts_with("<!") || rest.starts_with("<?") {
            flush_text!(i);
            i = match rest.find('>') {
                Some(p) => i + p + 1,
                None => b.len(),
            };
            text_start = i;
            continue;
        }
        // End tag
        if rest.starts_with("</") {
            let Some(end) = rest.find('>') else {
                i += 1;
                continue;
            };
            let name = rest[2..end].trim().to_ascii_lowercase();
            if name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() {
                i += 1;
                continue;
            }
            flush_text!(i);
            if let Some(pos) = stack.iter().rposition(|&n| dom.tag(n) == Some(name.as_str())) {
                if pos > 0 {
                    stack.truncate(pos);
                }
            }
            i += end + 1;
            text_start = i;
            continue;
        }
        // Start tag
        if rest.len() > 1 && rest.as_bytes()[1].is_ascii_alphabetic() {
            flush_text!(i);
            let (tag, attrs, self_closing, consumed) = parse_start_tag(rest);
            i += consumed;
            text_start = i;

            // Implied end tags.
            if BLOCK_CLOSES_P.contains(&tag.as_str()) {
                if let Some(&top) = stack.last() {
                    if dom.tag(top) == Some("p") {
                        stack.pop();
                    }
                }
            }
            if tag == "li" {
                if let Some(pos) = stack.iter().rposition(|&n| dom.tag(n) == Some("li")) {
                    let crossed_list = stack[pos..].iter().any(|&n| matches!(dom.tag(n), Some("ul" | "ol")));
                    if !crossed_list {
                        stack.truncate(pos);
                    }
                }
            }

            #[cfg(feature = "table")]
            crate::layout::table::implied_end_tags(&dom, &mut stack, &tag); // table: td/th/tr/thead/tbody/tfoot end tags
            let parent = *stack.last().unwrap();
            if tag == "wbr" {
                dom.push(parent, NodeKind::Text("\u{200b}".into())); // a place where the line may break
                continue;
            }
            let is_void = VOID.contains(&tag.as_str());
            let id = dom.push(parent, NodeKind::Element { tag: tag.clone(), attrs });
            if is_void || self_closing {
                continue;
            }
            if tag == "style" || tag == "script" || tag == "title" || tag == "textarea" {
                // Raw text until the matching close tag.
                let lower_rest = input[i..].to_ascii_lowercase();
                let close = format!("</{tag}");
                let end = lower_rest.find(&close).unwrap_or(lower_rest.len());
                if end > 0 {
                    let raw = &input[i..i + end];
                    let t = if tag == "title" || tag == "textarea" { decode_entities(raw) } else { raw.to_string() };
                    dom.push(id, NodeKind::Text(t));
                }
                i += end;
                if let Some(gt) = input[i..].find('>') {
                    i += gt + 1;
                } else {
                    i = b.len();
                }
                text_start = i;
                continue;
            }
            if stack.len() < MAX_DEPTH {
                stack.push(id);
            }
            continue;
        }
        i += 1;
    }
    flush_text!(b.len());
    dom
}

/// Returns (tag, attrs, self_closing, bytes consumed incl. `>`).
fn parse_start_tag(s: &str) -> (String, HashMap<String, String>, bool, usize) {
    let b = s.as_bytes();
    let mut i = 1;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let tag = s[1..i].to_ascii_lowercase();
    let mut attrs = HashMap::new();
    let mut self_closing = false;
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace()) {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] == b'>' {
            i += 1;
            break;
        }
        if b[i] == b'/' {
            if i + 1 < b.len() && b[i + 1] == b'>' {
                self_closing = true;
                i += 2;
                break;
            }
            i += 1;
            continue;
        }
        let ns = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'>' && !(b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'>') {
            i += 1;
        }
        let name = s[ns..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = decode_entities(&s[vs..i]);
                if i < b.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && !(b[i] == b'/' && b.get(i + 1) == Some(&b'>')) {
                    i += 1;
                }
                value = decode_entities(&s[vs..i]);
            }
        }
        if !name.is_empty() {
            attrs.entry(name).or_insert(value);
        }
    }
    (tag, attrs, self_closing, i)
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "bull" => "•",
        "middot" => "·",
        "larr" => "←",
        "rarr" => "→",
        "uarr" => "↑",
        "darr" => "↓",
        "hearts" => "♥",
        "times" => "×",
        "divide" => "÷",
        "minus" => "−",
        "plusmn" => "±",
        "deg" => "°",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "cent" => "¢",
        "sect" => "§",
        "para" => "¶",
        "check" => "✓",
        "star" => "☆",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwj" => "\u{200d}",
        "shy" => "\u{ad}",
        _ => return None,
    })
}

/// Decodes `&amp;`-style named and numeric character references. Unknown ones are kept verbatim.
/// References to 0x80-0x9f mean the Windows characters of these codes (`&#146;` is an apostrophe), as the HTML standard says.
fn legacy_code(n: u32) -> u32 {
    const WINDOWS: [u16; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, //
        0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
    ];
    if (0x80..0xa0).contains(&n) { WINDOWS[n as usize - 0x80] as u32 } else { n }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let semi = rest[1..].find(';').filter(|&e| e <= 10);
        if let Some(e) = semi {
            let ent = &rest[1..1 + e];
            let decoded = if let Some(num) = ent.strip_prefix('#') {
                let n = if let Some(h) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { num.parse::<u32>().ok() };
                n.map(legacy_code).and_then(char::from_u32).map(|c| c.to_string())
            } else {
                named_entity(ent).map(|s| s.to_string())
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                rest = &rest[e + 2..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_tree() {
        let d = parse("<div class=a id='x'>Hi <b>there</b><br>!</div>");
        let div = d.nodes[0].children[0];
        assert_eq!(d.tag(div), Some("div"));
        assert_eq!(d.attr(div, "class"), Some("a"));
        assert_eq!(d.attr(div, "id"), Some("x"));
        assert_eq!(d.nodes[div].children.len(), 4);
        assert_eq!(d.text_content(div), "Hi there!");
    }

    #[test]
    fn entities() {
        assert_eq!(decode_entities("a &amp; b &lt;c&gt; &quot;q&quot; &nbsp;&#65;&#x42; &bogus; &"), "a & b <c> \"q\" \u{a0}AB &bogus; &");
        assert_eq!(decode_entities("&#146;&#x85;&#150;&#160;&#127;"), "\u{2019}\u{2026}\u{2013}\u{a0}\u{7f}");
    }

    #[test]
    fn style_is_raw_text_and_comments_dropped() {
        let d = parse("<style>a>b{color:red}</style><!-- hi --><p>x</p>");
        assert_eq!(d.nodes[0].children.len(), 2);
        let st = d.nodes[0].children[0];
        assert_eq!(d.text_content(st), "a>b{color:red}");
    }

    #[test]
    fn unclosed_and_stray() {
        let d = parse("<div><span>a</div></b>text");
        assert_eq!(d.nodes[0].children.len(), 2);
        let d = parse("<ul><li>a<li>b</ul>");
        let ul = d.nodes[0].children[0];
        assert_eq!(d.nodes[ul].children.len(), 2);
    }

    #[test]
    fn nesting_is_capped() {
        let d = parse(&("<div>".repeat(5000) + "x"));
        let mut depth = 0;
        let mut at = 0;
        while let Some(&c) = d.nodes[at].children.last() {
            (at, depth) = (c, depth + 1);
        }
        assert!(depth <= MAX_DEPTH + 1, "{depth}");
        assert_eq!(d.text_content(0), "x");
    }

    #[test]
    fn attrs_forms() {
        let d = parse("<img src=\"a b\" disabled data-x=1/>");
        let img = d.nodes[0].children[0];
        assert_eq!(d.attr(img, "src"), Some("a b"));
        assert_eq!(d.attr(img, "disabled"), Some(""));
        assert_eq!(d.attr(img, "data-x"), Some("1"));
    }
}
