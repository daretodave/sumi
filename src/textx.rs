//! text-extra: synthetic italic/bold, `font-synthesis`, and other text layout extras.

use crate::css::{parse_len, parse_number, parse_px, Len, LenCtx};
use crate::style::{Style, TextAlign};
use tiny_skia::Transform;

/// Per-element extras (inherited).
#[derive(Clone, Debug, PartialEq)]
pub struct Tx2 {
    pub synth_weight: bool,
    pub synth_style: bool,
    pub word_spacing: f32,
    /// text-indent: (px, percent of the containing width)
    pub indent: (f32, f32),
    pub hanging: bool,
    pub each_line: bool,
    /// tab-size in spaces
    pub tab: f32,
    pub align_last: Option<TextAlign>,
}

impl Default for Tx2 {
    fn default() -> Self {
        Tx2 { synth_weight: true, synth_style: true, word_spacing: 0.0, indent: (0.0, 0.0), hanging: false, each_line: false, tab: 8.0, align_last: None }
    }
}

/// Handles a property; called for names the core does not know.
pub fn apply(s: &mut Style, name: &str, lv: &str, lctx: &LenCtx) {
    let cur = || s.tx2.as_deref().cloned().unwrap_or_default();
    match name {
        "word-spacing" => {
            let mut t = cur();
            t.word_spacing = if lv == "normal" { 0.0 } else if let Some(p) = parse_px(lv, lctx) { p } else { return };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "text-indent" => {
            let mut t = cur();
            t.indent = (0.0, 0.0);
            t.hanging = false;
            t.each_line = false;
            let mut any = false;
            for w in lv.split_whitespace() {
                match w {
                    "hanging" => t.hanging = true,
                    "each-line" => t.each_line = true,
                    _ => match parse_len(w, lctx) {
                        Some(Len::Px(p)) => { t.indent.0 = p; any = true }
                        Some(Len::Pct(p)) => { t.indent.1 = p / 100.0; any = true }
                        _ => return,
                    },
                }
            }
            if !any { return }
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "tab-size" | "-moz-tab-size" => {
            let mut t = cur();
            t.tab = if let Some(n) = parse_number(lv).filter(|n| *n >= 0.0) { n } else if let Some(p) = parse_px(lv, lctx) { p / (lctx.font_size * 0.28).max(1.0) } else { return };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        "text-align-last" => {
            let mut t = cur();
            t.align_last = match lv {
                "auto" => None,
                "left" | "start" => Some(TextAlign::Left),
                "right" | "end" => Some(TextAlign::Right),
                "center" => Some(TextAlign::Center),
                "justify" => Some(TextAlign::Justify),
                _ => return,
            };
            s.tx2 = Some(std::rc::Rc::new(t));
            return;
        }
        _ => {}
    }
    if name == "font-synthesis" {
        let mut t = Tx2 { synth_weight: false, synth_style: false, ..Tx2::default() };
        if lv != "none" {
            for w in lv.split_whitespace() {
                match w {
                    "weight" => t.synth_weight = true,
                    "style" => t.synth_style = true,
                    "small-caps" | "position" => {}
                    _ => return,
                }
            }
        }
        s.tx2 = Some(std::rc::Rc::new(t));
    } else if name == "font-synthesis-weight" || name == "font-synthesis-style" {
        let on = match lv {
            "auto" => true,
            "none" => false,
            _ => return,
        };
        let mut t = s.tx2.as_deref().cloned().unwrap_or_default();
        if name.ends_with("weight") { t.synth_weight = on } else { t.synth_style = on }
        s.tx2 = Some(std::rc::Rc::new(t));
    }
}

/// Oblique skew about 14 degrees (outline space is y-down, so the top moves right).
pub fn skew() -> Transform {
    Transform::from_row(1.0, 0.0, -0.2493, 1.0, 0.0, 0.0)
}

/// Whether synthetic italic / bold are needed for a glyph: (italic, bold).
pub fn needs(eng: &crate::text::TextEngine, font_id: cosmic_text::fontdb::ID, italic: bool, weight: u16, tx: Option<&Tx2>) -> (bool, bool) {
    let Some(face) = eng.fs.db().face(font_id) else { return (false, false) };
    let (ws, ss) = tx.map(|t| (t.synth_weight, t.synth_style)).unwrap_or((true, true));
    let it = italic && ss && face.style == cosmic_text::fontdb::Style::Normal;
    let bd = ws && weight >= 600 && face.weight.0 < 600;
    (it, bd)
}

/// Expands tab characters to the next tab stop (columns restart at each newline).
pub fn expand_tabs(text: &str, tab: f32) -> String {
    if !text.contains('\t') {
        return text.to_string();
    }
    let n = tab.round().max(1.0) as usize;
    let mut out = String::new();
    let mut col = 0usize;
    for c in text.chars() {
        match c {
            '\t' => {
                let k = n - col % n;
                out.extend(std::iter::repeat_n(' ', k));
                col += k;
            }
            '\n' => {
                out.push(c);
                col = 0;
            }
            _ => {
                out.push(c);
                col += 1;
            }
        }
    }
    out
}

