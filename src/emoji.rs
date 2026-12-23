//! emoji: color glyphs. Glyphs of fonts that carry COLR/CPAL layers (v0) or bitmap strikes (CBDT/CBLC, sbix) are
//! rasterized by swash at the exact device size and painted as images; every other glyph keeps using outlines.
//! COLR v1 (gradient paint graphs) is not supported by swash and is drawn as its plain base glyph.

use crate::css::Rgba;
use crate::text::TextEngine;
use cosmic_text::{CacheKey, CacheKeyFlags, LayoutGlyph, SwashContent, fontdb};
use std::collections::HashMap;
use tiny_skia::{FilterQuality, Mask, Pixmap, PixmapPaint, Transform};

type ImageKey = (fontdb::ID, u16, u32);

#[derive(Default)]
pub struct ColorCache {
    /// The color family used to route emoji sequences (None = no color font loaded).
    family: Option<Option<String>>,
    fonts: HashMap<fontdb::ID, bool>,
    images: HashMap<ImageKey, Option<(Pixmap, i32, i32)>>,
}

/// True when the font has color glyph tables.
fn is_color_font(eng: &mut TextEngine, id: fontdb::ID, weight: cosmic_text::Weight) -> bool {
    if let Some(v) = eng.color.fonts.get(&id) {
        return *v;
    }
    let v = eng
        .fs
        .get_font(id, weight)
        .map(|f| {
            let d = f.data();
            let n = d.get(4..6).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize).unwrap_or(0);
            (0..n).any(|i| d.get(12 + i * 16..16 + i * 16).is_some_and(|t| t == b"COLR" || t == b"CBDT" || t == b"sbix"))
        })
        .unwrap_or(false);
    eng.color.fonts.insert(id, v);
    v
}

/// `font-family: emoji` (and the Apple/Segoe/Noto names are matched by the normal lookup): the first installed color font.
pub fn resolve(eng: &mut TextEngine, list: &[String]) -> Option<String> {
    if !list.iter().any(|f| f.eq_ignore_ascii_case("emoji")) {
        return None;
    }
    #[cfg(feature = "system-fonts")]
    crate::sysfonts::ensure_loaded(eng);
    let ids: Vec<(fontdb::ID, String)> = eng.fs.db().faces().filter_map(|f| f.families.first().map(|(n, _)| (f.id, n.clone()))).collect();
    for (id, name) in ids {
        if is_color_font(eng, id, cosmic_text::Weight::NORMAL) {
            return Some(name);
        }
    }
    None
}

/// Paints `g` as a color image when its font has color glyphs. Returns false when the outline path should be used.
pub fn draw_color_glyph(eng: &mut TextEngine, g: &LayoutGlyph, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, force: Option<Rgba>) -> bool {
    if !is_color_font(eng, g.font_id, g.font_weight) {
        return false;
    }
    let scale = (ts.sx * ts.sx + ts.ky * ts.ky).sqrt().max(0.01);
    let px = g.font_size * scale;
    let key = (g.font_id, g.glyph_id, px.to_bits());
    if !eng.color.images.contains_key(&key) {
        let (ck, _, _) = CacheKey::new(g.font_id, g.glyph_id, px, (0.0, 0.0), g.font_weight, CacheKeyFlags::DISABLE_HINTING);
        let img = eng.glyph_image(ck).and_then(|im| {
            if im.content != SwashContent::Color || im.placement.width == 0 || im.placement.height == 0 {
                return None;
            }
            let mut pm = Pixmap::new(im.placement.width, im.placement.height)?;
            for (dst, src) in pm.data_mut().chunks_exact_mut(4).zip(im.data.chunks_exact(4)) {
                let a = src[3] as u32;
                dst[0] = ((src[0] as u32 * a + 127) / 255) as u8;
                dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
                dst[2] = ((src[2] as u32 * a + 127) / 255) as u8;
                dst[3] = src[3];
            }
            Some((pm, im.placement.left, im.placement.top))
        });
        if eng.color.images.len() > 2048 {
            eng.color.images.clear();
        }
        eng.color.images.insert(key, img);
    }
    let Some(Some((pm, left, top))) = eng.color.images.get_mut(&key) else { return false };
    if let Some(c) = force {
        // A shadow or clip pass: keep the silhouette, replace the color.
        let (r, gr, b, ca) = ((c.r * 255.0) as u32, (c.g * 255.0) as u32, (c.b * 255.0) as u32, c.a);
        let mut tinted = pm.clone();
        for p in tinted.data_mut().chunks_exact_mut(4) {
            let a = (p[3] as f32 * ca) as u32;
            p[0] = (r * a / 255) as u8;
            p[1] = (gr * a / 255) as u8;
            p[2] = (b * a / 255) as u8;
            p[3] = a as u8;
        }
        draw(target, &tinted, ts, scale, *left, *top, clip);
    } else {
        draw(target, pm, ts, scale, *left, *top, clip);
    }
    true
}

fn draw(target: &mut Pixmap, pm: &Pixmap, ts: Transform, scale: f32, left: i32, top: i32, clip: Option<&Mask>) {
    let t = ts.pre_scale(1.0 / scale, 1.0 / scale).pre_translate(left as f32, -(top as f32));
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    target.draw_pixmap(0, 0, pm.as_ref(), &paint, t, clip);
}

/// Name of the family that emoji sequences are routed to, when a color font is loaded.
pub fn emoji_family(eng: &mut TextEngine) -> Option<String> {
    if let Some(f) = &eng.color.family {
        return f.clone();
    }
    let f = resolve(eng, &["emoji".to_string()]);
    eng.color.family = Some(f.clone());
    f
}

const DEFAULT_EMOJI: &[(u32, u32)] = &[
    (0x231A, 0x231B), (0x23E9, 0x23EC), (0x23F0, 0x23F0), (0x23F3, 0x23F3), (0x25FD, 0x25FE), (0x2614, 0x2615), (0x2648, 0x2653),
    (0x267F, 0x267F), (0x2693, 0x2693), (0x26A1, 0x26A1), (0x26AA, 0x26AB), (0x26BD, 0x26BE), (0x26C4, 0x26C5), (0x26CE, 0x26CE),
    (0x26D4, 0x26D4), (0x26EA, 0x26EA), (0x26F2, 0x26F3), (0x26F5, 0x26F5), (0x26FA, 0x26FA), (0x26FD, 0x26FD), (0x2705, 0x2705),
    (0x270A, 0x270B), (0x2728, 0x2728), (0x274C, 0x274C), (0x274E, 0x274E), (0x2753, 0x2755), (0x2757, 0x2757), (0x2795, 0x2797),
    (0x27B0, 0x27B0), (0x27BF, 0x27BF), (0x2B1B, 0x2B1C), (0x2B50, 0x2B50), (0x2B55, 0x2B55), (0x1F004, 0x1F004), (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E), (0x1F191, 0x1F19A), (0x1F201, 0x1F201), (0x1F300, 0x1F64F), (0x1F680, 0x1F6FF), (0x1F7E0, 0x1F7EB),
    (0x1F90C, 0x1F9FF), (0x1FA70, 0x1FAFF),
];

fn is_default_emoji(c: char) -> bool {
    let c = c as u32;
    !(0x1F3FB..=0x1F3FF).contains(&c) && DEFAULT_EMOJI.iter().any(|&(a, b)| (a..=b).contains(&c))
}
fn is_skin(c: char) -> bool {
    ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}
fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Length (in chars) of the emoji sequence at the start of `s`, if one starts there.
fn emoji_len(s: &[char]) -> Option<usize> {
    let c = *s.first()?;
    let vs16 = |i: usize| s.get(i) == Some(&'\u{FE0F}');
    if is_regional(c) {
        return Some(if s.get(1).is_some_and(|&d| is_regional(d)) { 2 } else { 1 });
    }
    if !(is_default_emoji(c) || vs16(1)) {
        return None;
    }
    let mut i = 1;
    loop {
        // modifiers of the current element
        while let Some(&m) = s.get(i) {
            if m == '\u{FE0F}' || is_skin(m) || m == '\u{20E3}' || ('\u{E0020}'..='\u{E007F}').contains(&m) {
                i += 1;
            } else {
                break;
            }
        }
        if s.get(i) == Some(&'\u{200D}') && s.get(i + 1).is_some_and(|&n| (n as u32) > 0x2000 && !n.is_ascii()) {
            i += 2;
        } else {
            return Some(i);
        }
    }
}

/// Splits spans so every emoji sequence is its own span shaped with the color family.
pub fn split_spans<'a>(spans: Vec<(&'a str, cosmic_text::Attrs<'a>)>, fam: &'a str) -> Vec<(&'a str, cosmic_text::Attrs<'a>)> {
    let mut out = Vec::with_capacity(spans.len());
    for (text, attrs) in spans {
        if text.is_ascii() {
            out.push((text, attrs));
            continue;
        }
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let cs: Vec<char> = chars.iter().map(|c| c.1).collect();
        let byte = |i: usize| chars.get(i).map(|c| c.0).unwrap_or(text.len());
        let (mut start, mut i) = (0usize, 0usize);
        while i < cs.len() {
            match emoji_len(&cs[i..]) {
                Some(n) => {
                    if i > start {
                        out.push((&text[byte(start)..byte(i)], attrs.clone()));
                    }
                    out.push((&text[byte(i)..byte(i + n)], attrs.clone().family(cosmic_text::Family::Name(fam))));
                    i += n;
                    start = i;
                }
                None => i += 1,
            }
        }
        if start < cs.len() {
            out.push((&text[byte(start)..], attrs.clone()));
        }
    }
    out
}
