//! text-extra: synthetic italic/bold, `font-synthesis`, and other text layout extras.

use crate::style::Style;
use tiny_skia::Transform;

/// Per-element extras (inherited).
#[derive(Clone, Debug, PartialEq)]
pub struct Tx2 {
    pub synth_weight: bool,
    pub synth_style: bool,
}

impl Default for Tx2 {
    fn default() -> Self {
        Tx2 { synth_weight: true, synth_style: true }
    }
}

/// Handles a property; called for names the core does not know.
pub fn apply(s: &mut Style, name: &str, lv: &str) {
    if name == "font-synthesis" {
        let mut t = Tx2 { synth_weight: false, synth_style: false };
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
