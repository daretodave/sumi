//! Line boxes: text tokenizing and greedy line breaking (pure functions, no layout state).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AtomKind {
    Text { item: usize, s: usize, e: usize, sp_e: usize },
    Start(usize),
    End(usize),
    Atomic(usize),
    /// Marks the place of an out-of-flow box. Takes no room.
    Out(usize),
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
    /// Width of the hyphen that shows when a line ends here (after a soft hyphen).
    pub hyphen: f32,
    /// Bidi level of the content and of the space after it.
    pub level: (u8, u8),
}

impl Atom {
    pub fn new(kind: AtomKind, w: f32, owner: Option<usize>) -> Atom {
        Atom { kind, w, sp: 0.0, brk: false, owner, hyphen: 0.0, level: (0, 0) }
    }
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

/// Where a line may break inside `text`: `out[p]` tells whether it may break before byte `p`. This is UAX #14, except that
/// browsers are much stricter between two ASCII characters ("and/or" and "a.b" stay whole).
pub fn break_points(text: &str) -> Vec<bool> {
    let mut out = vec![false; text.len() + 1];
    for (p, _) in unicode_linebreak::linebreaks(text) {
        out[p] = p < text.len();
    }
    let (mut before, mut prev) = ('\0', '\0');
    for (p, c) in text.char_indices() {
        if prev == ' ' || c == ' ' {
            out[p] = c != ' ';
        } else if prev.is_ascii_graphic() && c.is_ascii_graphic() {
            out[p] = ascii_break(before, prev, c);
        }
        (before, prev) = (prev, c);
    }
    out
}

/// Chrome's rules for a break between the ASCII characters `a` and `b` (measured for every pair).
fn ascii_break(before: char, a: char, b: char) -> bool {
    let closes = matches!(b, '!' | ')' | ',' | '.' | '/' | ':' | ';' | '?' | ']' | '}');
    match a {
        '?' => !closes && !matches!(b, '"' | '\''),
        '-' if b.is_ascii_digit() => before.is_ascii_alphanumeric(), // not after a minus sign
        '-' => !closes && b != '$',
        '!' | '"' | '#' | '%' | '&' | ')' | '*' | '+' | ',' | '.' | ':' | ';' | '=' | '>' | '\\' | ']' | '|' | '}' | '~' => matches!(b, '(' | '<' | '[' | '{'),
        _ => false,
    }
}

/// Splits text into unbreakable words plus their trailing space. `can_break(p)`: a break is allowed before byte `p`.
pub fn tokenize(text: &str, collapses: bool, wraps: bool, keep_nl: bool, can_break: impl Fn(usize) -> bool) -> Vec<Tok> {
    let mut out = vec![];
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut ws = 0usize; // word start
    let mut i = 0;
    let n = chars.len();
    let byte = |k: usize| if k < n { chars[k].0 } else { text.len() };
    while i < n {
        let (b, c) = chars[i];
        let next = byte(i + 1);
        if c == '\n' && keep_nl {
            out.push(Tok { s: ws, e: b, sp_s: b, sp_e: b, brk: false, hard: true });
            ws = b + 1;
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
            continue;
        } else if wraps && can_break(next) {
            let e = if c == '\u{200b}' { b } else { next };
            out.push(Tok { s: ws, e, sp_s: e, sp_e: e, brk: true, hard: false });
            ws = next;
        }
        i += 1;
    }
    if ws < text.len() {
        out.push(Tok { s: ws, e: text.len(), sp_s: text.len(), sp_e: text.len(), brk: false, hard: false });
    }
    out
}

/// Whether text may be cut after byte `k` without splitting an accent, a skin tone or a joined emoji from its base.
pub fn cut_ok(t: &str, k: usize) -> bool {
    let joins = |c: char| matches!(c as u32, 0x300..=0x36F | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0x20D0..=0x20FF);
    t.is_char_boundary(k) && !t[k..].chars().next().is_some_and(joins) && !t[..k].ends_with('\u{200d}')
}

/// `overflow-wrap: anywhere | break-word`: cuts every word that is wider than a whole line into pieces that fit.
/// `offsets(item)` returns the text of an item and the x offset of each of its bytes, or None if it must stay whole.
pub fn split_long<'t>(atoms: Vec<Atom>, avail: f32, offsets: impl Fn(usize) -> Option<(&'t str, &'t [f32])>) -> Vec<Atom> {
    if !atoms.iter().any(|a| a.w > avail + 0.01 && matches!(a.kind, AtomKind::Text { .. })) {
        return atoms;
    }
    let mut out = Vec::with_capacity(atoms.len() + 8);
    let mut glued = 0.0f32; // what already stands on the line and cannot be separated from the next word
    for a in atoms {
        let long = match a.kind {
            AtomKind::Text { item, s, e, sp_e } if a.w > avail + 0.01 => offsets(item).map(|o| (item, s, e, sp_e, o)),
            _ => None,
        };
        let Some((item, s, e, sp_e, (t, pos))) = long else {
            glued = if a.brk || a.kind == AtomKind::Br { 0.0 } else { glued + a.w };
            out.push(a);
            continue;
        };
        let (mut from, mut last, mut room) = (s, s, (avail - glued).max(0.0));
        for k in t[s..e].char_indices().map(|(i, c)| s + i + c.len_utf8()).filter(|&k| k == e || cut_ok(t, k)) {
            if pos[k] - pos[from] > room + 0.01 && last > from {
                out.push(Atom { kind: AtomKind::Text { item, s: from, e: last, sp_e: last }, w: pos[last] - pos[from], sp: 0.0, brk: true, hyphen: 0.0, ..a });
                (from, room) = (last, avail);
            }
            last = k;
        }
        let w = pos[e] - pos[from];
        out.push(Atom { kind: AtomKind::Text { item, s: from, e, sp_e }, w, ..a });
        glued = if a.brk { 0.0 } else { w };
    }
    out
}

/// Greedy line breaking. Returns atom ranges per line; a hard break `Br` atom ends its line (and is included).
/// The end of an inline box (`End`) always stays with what stands before it.
pub fn break_lines(atoms: &[Atom], avail: Option<f32>) -> Vec<(usize, usize)> {
    let solid = |a: &Atom| a.w > 0.0 || matches!(a.kind, AtomKind::Atomic(_));
    let ends = |i: usize| matches!(atoms.get(i).map(|a| a.kind), Some(AtomKind::End(_)));
    let mut lines = vec![];
    let mut start = 0usize;
    let mut x = 0.0f32;
    let mut has_content = false;
    let mut last_brk: Option<usize> = None;
    let mut may_break = false; // after the last atom, not counting the box ends since
    let mut i = 0;
    while i < atoms.len() {
        let a = atoms[i];
        if a.kind == AtomKind::Br {
            i += 1;
            while ends(i) {
                i += 1;
            }
            lines.push((start, i));
            (start, x, has_content, last_brk, may_break) = (i, 0.0, false, None, false);
            continue;
        }
        let lead = !has_content && a.w == 0.0 && matches!(a.kind, AtomKind::Text { .. });
        if let (Some(av), Some(b)) = (avail, last_brk) {
            if has_content && x + a.w > av + 0.01 {
                lines.push((start, b));
                start = b;
                x = atoms[b..i].iter().map(|p| p.w + p.sp).sum();
                has_content = atoms[b..i].iter().any(solid);
                last_brk = None;
                continue;
            }
        }
        if !ends(i) {
            may_break = a.brk && avail.is_none_or(|av| a.hyphen == 0.0 || x + a.w + a.hyphen <= av + 0.01);
        }
        x += a.w + if lead { 0.0 } else { a.sp };
        has_content |= solid(&a);
        i += 1;
        if may_break && !ends(i) {
            last_brk = Some(i);
        }
    }
    if start < atoms.len() || lines.is_empty() {
        lines.push((start, atoms.len()));
    }
    lines
}

/// `text-wrap: balance`: lines as even as possible without needing more of them.
pub fn balance_lines(atoms: &[Atom], avail: f32) -> Vec<(usize, usize)> {
    let lines = break_lines(atoms, Some(avail));
    if lines.len() < 2 {
        return lines;
    }
    let (mut lo, mut hi) = (0.0f32, avail);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.0;
        if break_lines(atoms, Some(mid)).len() <= lines.len() { hi = mid } else { lo = mid }
    }
    break_lines(atoms, Some(hi))
}

/// Order in which the parts of a line are drawn from left to right, given their bidi levels (UAX #9, rule L2).
pub fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    for lv in (1..=levels.iter().copied().max().unwrap_or(0)).rev() {
        let mut i = 0;
        while i < order.len() {
            let n = order[i..].iter().take_while(|&&k| levels[k] >= lv).count();
            order[i..i + n].reverse();
            i += n.max(1);
        }
    }
    order
}

/// Whether any character is written from right to left.
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x590..=0x8FF | 0x200F | 0x202B | 0x202E | 0x2067 | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text with a bar at every break point.
    fn cut(t: &str) -> String {
        let b = break_points(t);
        t.char_indices().fold(String::new(), |mut o, (p, c)| {
            if b[p] {
                o.push('|');
            }
            o.push(c);
            o
        })
    }

    #[test]
    fn ascii_breaks_like_chrome() {
        assert_eq!(cut("and/or a.b e.g. x"), "and/or |a.b |e.g. |x");
        assert_eq!(cut("alpha-beta 2024-03 -5 $-5"), "alpha-|beta |2024-|03 |-5 |$-5");
        assert_eq!(cut("what?yes ok?! end)(start"), "what?|yes |ok?! |end)|(start");
    }

    #[test]
    fn other_scripts_follow_uax14() {
        assert_eq!(cut("a\u{2014}b\u{2013}c"), "a|\u{2014}|b\u{2013}|c");
        assert_eq!(cut("a\u{a0}b\u{2060}c"), "a\u{a0}b\u{2060}c");
        assert_eq!(cut("\u{6f22}\u{5b57}\u{3002}x"), "\u{6f22}|\u{5b57}\u{3002}|x");
        // a box in the line (U+FFFC) can be left on either side, but keeps its punctuation
        assert_eq!(cut("ab\u{fffc}cd (\u{fffc})"), "ab|\u{fffc}|cd |(\u{fffc})");
    }

    fn word(item: usize, w: f32, brk: bool) -> Atom {
        Atom { brk, ..Atom::new(AtomKind::Text { item, s: 0, e: 4, sp_e: 4 }, w, None) }
    }

    #[test]
    fn long_words_are_cut_to_fit() {
        let pos = [0.0, 10.0, 20.0, 30.0, 40.0];
        let out = split_long(vec![word(0, 40.0, false)], 25.0, |_| Some(("abcd", &pos[..])));
        assert_eq!(out.iter().map(|a| a.w).collect::<Vec<_>>(), [20.0, 20.0]);
        assert!(out[0].brk && !out[1].brk);
        let whole = split_long(vec![word(0, 40.0, false)], 25.0, |_| None);
        assert_eq!(whole.len(), 1);
    }

    #[test]
    fn balanced_lines_are_even() {
        let words: Vec<Atom> = (0..5).map(|i| word(i, 20.0, true)).collect();
        assert_eq!(break_lines(&words, Some(85.0)), [(0, 4), (4, 5)]);
        assert_eq!(balance_lines(&words, 85.0), [(0, 3), (3, 5)]);
    }

    #[test]
    fn hyphens_need_room() {
        let mut soft = word(0, 20.0, true);
        soft.hyphen = 6.0;
        let words = [word(1, 20.0, true), soft, word(2, 20.0, false)];
        assert_eq!(break_lines(&words, Some(46.0)), [(0, 2), (2, 3)]);
        assert_eq!(break_lines(&words, Some(45.0)), [(0, 1), (1, 3)]);
    }

    #[test]
    fn right_to_left_runs_are_reversed() {
        assert_eq!(visual_order(&[0, 1, 1, 0]), [0, 2, 1, 3]);
        assert_eq!(visual_order(&[1, 1, 2, 2, 1]), [4, 2, 3, 1, 0]);
    }

    #[test]
    fn accents_and_joined_emoji_stay_whole() {
        assert!(!cut_ok("e\u{301}x", 1) && cut_ok("e\u{301}x", 3));
        assert!(!cut_ok("\u{1f468}\u{200d}\u{1f33e}", 4) && !cut_ok("\u{1f468}\u{200d}\u{1f33e}", 7));
    }
}
