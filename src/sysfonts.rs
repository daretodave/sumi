//! system-fonts: loads the operating system's fonts into the font database on first need (native only; on
//! wasm32 every function here does nothing) and maps generic family names to installed families.

use crate::text::{Run, TextEngine};

/// Candidate families per generic name, best first.
fn candidates(generic: &str) -> Option<&'static [&'static str]> {
    Some(match generic {
        "sans-serif" | "ui-sans-serif" => &["Arial", "Helvetica", "Helvetica Neue", "Liberation Sans", "DejaVu Sans", "Noto Sans", "Roboto", "Ubuntu", "Segoe UI"],
        "serif" | "ui-serif" => &["Times New Roman", "Times", "Georgia", "Liberation Serif", "DejaVu Serif", "Noto Serif"],
        "monospace" | "ui-monospace" => &["Consolas", "Courier New", "Menlo", "Monaco", "Liberation Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Ubuntu Mono"],
        "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-rounded" => {
            &["Segoe UI", "SF Pro Text", "Helvetica Neue", "Cantarell", "Ubuntu", "Roboto", "Noto Sans", "DejaVu Sans", "Arial"]
        }
        "cursive" => &["Comic Sans MS", "Apple Chancery", "URW Chancery L", "Z003", "Segoe Script"],
        "fantasy" => &["Impact", "Papyrus", "Haettenschweiler", "Luminari"],
        _ => return None,
    })
}

/// Loads the OS fonts once. Returns whether anything new may have become available.
pub fn ensure_loaded(eng: &mut TextEngine) {
    if eng.sys_loaded {
        return;
    }
    eng.sys_loaded = true;
    #[cfg(not(target_arch = "wasm32"))]
    {
        eng.fs.db_mut().load_system_fonts();
        let mut add = vec![];
        for face in eng.fs.db().faces() {
            for (name, _) in &face.families {
                add.push(name.clone());
            }
        }
        for name in add {
            eng.add_family_name(&name);
        }
    }
}

/// Maps the first family of `list` that is a generic name or an installed system family.
pub fn resolve(eng: &mut TextEngine, list: &[String]) -> Option<String> {
    for f in list {
        let lower = f.to_lowercase();
        if let Some(c) = eng.family_canonical(&lower) {
            if !eng.sys_loaded || candidates(&lower).is_none() {
                return Some(c);
            }
        }
        let is_generic = candidates(&lower).is_some();
        if !eng.sys_loaded && (is_generic || lower == "emoji" || !lower.is_empty()) {
            ensure_loaded(eng);
            if let Some(c) = eng.family_canonical(&lower) {
                if !is_generic {
                    return Some(c);
                }
            }
        }
        if let Some(c) = candidates(&lower) {
            for cand in c {
                if let Some(found) = eng.family_canonical(&cand.to_lowercase()) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Loads OS fonts as soon as a run contains non-ASCII text, which may need glyph fallback or emoji.
pub fn before_layout(eng: &mut TextEngine, runs: &[Run]) {
    if !eng.sys_loaded && runs.iter().any(|r| !r.text.is_ascii()) {
        ensure_loaded(eng);
    }
}
