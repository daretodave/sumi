//! `@font-face` support: parses the rules out of the author CSS, decodes `data:` font sources (TTF, OTF, TTC and
//! WOFF 1; WOFF2 needs a Brotli decoder and is skipped) and lists the remote sources the core cannot fetch.

use crate::css::{parse_declarations, split_top, strip_comments};
use crate::text::TextEngine;
use std::sync::Arc;

/// A decoded face ready to register with the text engine.
pub struct Face {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
    pub data: Arc<Vec<u8>>,
}

#[derive(Default)]
pub struct Parsed {
    pub faces: Vec<Face>,
    /// `url(http...)` / `url(//...)` sources of rules that had no usable embedded source.
    pub remote: Vec<String>,
}

/// Bodies of every `@font-face { ... }` rule (top level or nested in a block).
fn rule_bodies(css: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(p) = css[from..].find("@font-face") {
        let start = from + p + "@font-face".len();
        let Some(open) = css[start..].find('{') else { break };
        let bs = start + open + 1;
        // The body may contain `}` only inside strings/urls, which have none in practice; take the next brace.
        let Some(close) = css[bs..].find('}') else {
            out.push(&css[bs..]);
            break;
        };
        out.push(&css[bs..bs + close]);
        from = bs + close + 1;
    }
    out
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches(|c| c == '"' || c == '\'').trim()
}

/// `url(...)` argument of a src item.
fn url_of(item: &str) -> Option<&str> {
    let i = item.find("url(")?;
    let rest = &item[i + 4..];
    let end = rest.rfind(')')?;
    // `format(...)` follows the url; cut at the first `)` that is outside quotes.
    let inner = &rest[..end];
    let mut q: Option<char> = None;
    let mut cut = inner.len();
    for (k, c) in inner.char_indices() {
        match q {
            Some(qc) if c == qc => q = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => q = Some(c),
            None if c == ')' => {
                cut = k;
                break;
            }
            _ => {}
        }
    }
    Some(unquote(&inner[..cut]))
}

fn parse_weight(v: &str) -> u16 {
    let v = v.trim().to_ascii_lowercase();
    let nums: Vec<f32> = v.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    match (v.as_str(), nums.as_slice()) {
        ("bold", _) => 700,
        ("normal", _) => 400,
        (_, [a]) => *a as u16,
        // A range: register at 400 when it covers it (variable fonts then pick weights by axis), else the nearest end.
        (_, [a, b]) => 400u16.clamp(*a as u16, *b as u16),
        _ => 400,
    }
}

/// Weight span of the declaration, used to decide whether one face may serve a bold request too.
pub fn parse(css: &str) -> Parsed {
    let css = strip_comments(css);
    let mut out = Parsed::default();
    for body in rule_bodies(&css) {
        let (mut family, mut weight, mut italic, mut src) = (String::new(), 400u16, false, String::new());
        for d in parse_declarations(body) {
            match d.name.as_str() {
                "font-family" => family = unquote(&d.value).to_string(),
                "font-weight" => weight = parse_weight(&d.value),
                "font-style" => italic = d.value.contains("italic") || d.value.contains("oblique"),
                "src" => src = d.value.clone(),
                _ => {}
            }
        }
        if family.is_empty() || src.is_empty() {
            continue;
        }
        let mut remote = vec![];
        let mut done = false;
        for item in split_top(&src, ',') {
            let Some(url) = url_of(item) else { continue };
            if url.starts_with("data:") {
                if let Some((_, bytes)) = crate::img::data_uri_bytes(url) {
                    if let Some(sfnt) = to_sfnt(bytes) {
                        out.faces.push(Face { family: family.clone(), weight, italic, data: Arc::new(sfnt) });
                        done = true;
                        break;
                    }
                }
            } else if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("//") {
                remote.push(url.to_string());
            }
        }
        if !done {
            out.remote.extend(remote);
        }
    }
    out
}

/// Registers the faces of `css` with the engine (idempotent per face).
pub fn register(css: &str, eng: &mut TextEngine) {
    if !css.contains("@font-face") {
        return;
    }
    for f in parse(css).faces {
        eng.add_face(&f.family, f.data, f.weight, f.italic);
    }
}

/// Remote font URLs of `@font-face` rules found in the `<style>` blocks of `html` and in `css` that Sumi did not
/// load (it never touches the network). A caller can fetch them and pass the bytes via the `fonts` option.
pub fn remote_urls(html: &str, css: &str) -> Vec<String> {
    let dom = crate::html::parse(html);
    let mut all = String::new();
    for (id, node) in dom.nodes.iter().enumerate() {
        if matches!(&node.kind, crate::html::NodeKind::Element { tag, .. } if tag == "style") {
            all.push_str(&dom.text_content(id));
            all.push('\n');
        }
    }
    all.push_str(css);
    let mut v = parse(&all).remote;
    v.dedup();
    v
}

/// Returns an sfnt (TTF/OTF/TTC) for raw font bytes; unwraps WOFF 1, rejects WOFF2 and unknown data.
fn to_sfnt(b: Vec<u8>) -> Option<Vec<u8>> {
    match b.get(..4)? {
        b"wOFF" => woff1(&b),
        #[cfg(feature = "woff2")]
        b"wOF2" => crate::woff2::decode(&b), // woff2
        #[cfg(not(feature = "woff2"))]
        b"wOF2" => None,
        [0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf" => Some(b),
        _ => None,
    }
}

fn be16(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
}
fn be32(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

fn woff1(b: &[u8]) -> Option<Vec<u8>> {
    let n = be16(b, 12)?;
    let mut tables = vec![];
    for i in 0..n {
        let e = 44 + i * 20;
        let (off, comp, orig) = (be32(b, e + 4)?, be32(b, e + 8)?, be32(b, e + 12)?);
        let raw = b.get(off..off.checked_add(comp)?)?;
        let data = if comp < orig {
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, 64 << 20).ok()?
        } else {
            raw.to_vec()
        };
        tables.push((b.get(e..e + 4)?, b.get(e + 16..e + 20)?, data));
    }
    let mut out = Vec::new();
    out.extend_from_slice(b.get(4..8)?);
    out.extend_from_slice(&(n as u16).to_be_bytes());
    let mut pow = 1usize;
    let mut log = 0u16;
    while pow * 2 <= n {
        pow *= 2;
        log += 1;
    }
    out.extend_from_slice(&((pow * 16) as u16).to_be_bytes());
    out.extend_from_slice(&log.to_be_bytes());
    out.extend_from_slice(&((n * 16 - pow * 16) as u16).to_be_bytes());
    let mut offset = 12 + 16 * n;
    for (tag, sum, data) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(sum);
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += (data.len() + 3) & !3;
    }
    for (_, _, data) in &tables {
        out.extend_from_slice(data);
        out.resize((out.len() + 3) & !3, 0);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_and_garbage_sources() {
        let p = parse("@font-face{font-family:'X';src:url(data:font/ttf;base64,AAAA) format('truetype'), url(https://a.test/x.woff2)} @font-face{font-family:Y;src:url('https://a.test/y.ttf') format('truetype')}");
        assert!(p.faces.is_empty());
        assert_eq!(p.remote, vec!["https://a.test/x.woff2", "https://a.test/y.ttf"]);
    }
}
