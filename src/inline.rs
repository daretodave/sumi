//! Standards mode: text tokenizing and greedy line breaking (pure functions, no layout state).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AtomKind {
    Text { item: usize, s: usize, e: usize, sp_e: usize },
    Start(usize),
    End(usize),
    Atomic(usize),
    Br,
}

#[derive(Clone, Copy, Debug)]
pub struct Atom {
    pub kind: AtomKind,
    /// Width without the trailing collapsible space.
    pub w: f32,
    /// Trailing space width (hangs at line end).
    pub sp: f32,
    /// A line break is allowed after this atom.
    pub brk: bool,
    /// Innermost inline box owning this atom.
    pub owner: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub s: usize,
    pub e: usize,
    pub sp_s: usize,
    pub sp_e: usize,
    pub brk: bool,
    pub hard: bool,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF)
}

/// Splits text into unbreakable words plus their trailing space.
pub fn tokenize(text: &str, collapses: bool, wraps: bool, keep_nl: bool, break_all: bool) -> Vec<Tok> {
    let mut out = vec![];
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut ws = 0usize; // word start
    let mut i = 0;
    let n = chars.len();
    let byte = |k: usize| if k < n { chars[k].0 } else { text.len() };
    while i < n {
        let (b, c) = chars[i];
        if c == '\n' && keep_nl {
            out.push(Tok { s: ws, e: b, sp_s: b, sp_e: b, brk: false, hard: true });
            ws = b + 1;
            i += 1;
        } else if c == ' ' && (collapses || wraps) {
            let mut j = i;
            while j < n && chars[j].1 == ' ' {
                j += 1;
                if collapses {
                    break;
                }
            }
            out.push(Tok { s: ws, e: b, sp_s: b, sp_e: byte(j), brk: wraps, hard: false });
            ws = byte(j);
            i = j;
        } else if wraps && (c == '\u{200b}' || (c == '-' && i > 0 && chars[i - 1].1.is_alphanumeric() && i + 1 < n && chars[i + 1].1.is_alphanumeric()) || is_cjk(c) || break_all) {
            let e = if c == '\u{200b}' { b } else { byte(i + 1) };
            out.push(Tok { s: ws, e, sp_s: e, sp_e: e, brk: true, hard: false });
            ws = byte(i + 1);
            i += 1;
        } else {
            i += 1;
        }
    }
    if ws < text.len() {
        out.push(Tok { s: ws, e: text.len(), sp_s: text.len(), sp_e: text.len(), brk: false, hard: false });
    }
    out
}

/// Greedy line breaking. Returns atom ranges per line; a hard break `Br` atom ends its line (and is included).
pub fn break_lines(atoms: &[Atom], avail: Option<f32>) -> Vec<(usize, usize)> {
    let mut lines = vec![];
    let mut start = 0usize;
    let mut x = 0.0f32;
    let mut last_brk: Option<usize> = None;
    let mut i = 0;
    while i < atoms.len() {
        let a = atoms[i];
        if a.kind == AtomKind::Br {
            lines.push((start, i + 1));
            start = i + 1;
            x = 0.0;
            last_brk = None;
            i += 1;
            continue;
        }
        let has_content = atoms[start..i].iter().any(|p| p.w > 0.0 || matches!(p.kind, AtomKind::Atomic(_)));
        let lead = !has_content && a.w == 0.0 && matches!(a.kind, AtomKind::Text { .. });
        if let Some(av) = avail {
            if has_content && x + a.w > av + 0.01 {
                if let Some(mut b) = last_brk {
                    while b < i && matches!(atoms[b].kind, AtomKind::End(_)) {
                        b += 1;
                    }
                    lines.push((start, b));
                    start = b;
                    x = atoms[b..i].iter().map(|p| p.w + p.sp).sum();
                    last_brk = None;
                    continue;
                }
            }
        }
        x += a.w + if lead { 0.0 } else { a.sp };
        if a.brk {
            last_brk = Some(i + 1);
        }
        i += 1;
    }
    if start < atoms.len() || lines.is_empty() {
        lines.push((start, atoms.len()));
    }
    lines
}
