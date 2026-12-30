//! Font management, shaping and line layout (cosmic-text), plus glyph outlines as tiny-skia paths.

use crate::css::Rgba;
use crate::shadow::Shadow;
use crate::style::{TextAlign, TextDeco};
use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Command, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, LayoutGlyph,
    Metrics, Shaping, Style as FontStyle, SwashCache, Weight, Wrap, fontdb,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// A user supplied font face.
#[derive(Clone)]
pub struct FontInput {
    pub name: String,
    pub data: Arc<Vec<u8>>,
    pub weight: u16,
    pub italic: bool,
}

#[cfg(feature = "bundled-font")]
const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter_400Regular.ttf"),
    include_bytes!("../fonts/Inter_400Regular_Italic.ttf"),
    include_bytes!("../fonts/Inter_700Bold.ttf"),
    include_bytes!("../fonts/Inter_700Bold_Italic.ttf"),
];

pub struct TextEngine {
    pub fs: FontSystem,
    swash: SwashCache,
    /// lowercase family name -> canonical name
    families: HashMap<String, String>,
    pub default_family: String,
    ratios: HashMap<fontdb::ID, f32>,
    paths: HashMap<(fontdb::ID, u16, u32, u16), Option<Rc<tiny_skia::Path>>>,
    /// fontface: hashes of the @font-face faces already registered with this engine.
    added: std::collections::HashSet<u64>,
    #[cfg(feature = "system-fonts")]
    pub(crate) sys_loaded: bool, // system-fonts: the OS fonts have been loaded into the database
    #[cfg(feature = "emoji")]
    pub(crate) color: crate::emoji::ColorCache, // emoji: color glyph images and per-font color detection
}

impl TextEngine {
    pub fn new(user_fonts: &[FontInput]) -> TextEngine {
        let mut db = fontdb::Database::new();
        #[cfg(feature = "bundled-font")]
        for bytes in BUNDLED {
            db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        }
        for f in user_fonts {
            let ids = db.load_font_source(fontdb::Source::Binary(font_bytes(&f.data)));
            for id in ids {
                if let Some(mut info) = db.face(id).cloned() {
                    db.remove_face(id);
                    info.families = vec![(f.name.clone(), fontdb::Language::English_UnitedStates)];
                    info.weight = Weight(f.weight);
                    info.style = if f.italic { FontStyle::Italic } else { FontStyle::Normal };
                    db.push_face_info(info);
                }
            }
        }
        let mut families = HashMap::new();
        for face in db.faces() {
            if let Some((name, _)) = face.families.first() {
                families.entry(name.to_lowercase()).or_insert_with(|| name.clone());
            }
        }
        let default_family = if families.contains_key("inter") {
            "Inter".to_string()
        } else {
            user_fonts.first().map(|f| f.name.clone()).unwrap_or_else(|| "Inter".to_string())
        };
        db.set_sans_serif_family(default_family.clone());
        db.set_serif_family(default_family.clone());
        db.set_monospace_family(default_family.clone());
        db.set_cursive_family(default_family.clone());
        db.set_fantasy_family(default_family.clone());
        let fs = FontSystem::new_with_locale_and_db("en-US".to_string(), db);
        TextEngine { fs, swash: SwashCache::new(), families, default_family, ratios: HashMap::new(), paths: HashMap::new(), added: Default::default(), #[cfg(feature = "system-fonts")] sys_loaded: false, #[cfg(feature = "emoji")] color: Default::default() }
    }

    /// fontface: registers an `@font-face` face under `name` (once per distinct face).
    pub fn add_face(&mut self, name: &str, data: Arc<Vec<u8>>, weight: u16, italic: bool) {
        let mut h: u64 = 0xcbf29ce484222325;
        let head = name.bytes().chain([weight as u8, (weight >> 8) as u8, italic as u8]).chain(data.len().to_le_bytes());
        for b in head.chain(data.iter().step_by((data.len() / 2048).max(1)).copied()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        if !self.added.insert(h) {
            return;
        }
        let db = self.fs.db_mut();
        for id in db.load_font_source(fontdb::Source::Binary(font_bytes(&data))) {
            if let Some(mut info) = db.face(id).cloned() {
                db.remove_face(id);
                info.families = vec![(name.to_string(), fontdb::Language::English_UnitedStates)];
                info.weight = Weight(weight);
                info.style = if italic { FontStyle::Italic } else { FontStyle::Normal };
                db.push_face_info(info);
            }
        }
        self.families.entry(name.to_lowercase()).or_insert_with(|| name.to_string());
    }

    /// system-fonts / emoji: canonical name of a registered family (lookup key is lowercase).
    #[cfg(feature = "system-fonts")]
    pub(crate) fn family_canonical(&self, lower: &str) -> Option<String> {
        self.families.get(lower).cloned()
    }

    /// system-fonts: makes a family name known to `resolve_family` (first registration wins).
    #[cfg(all(feature = "system-fonts", not(target_arch = "wasm32")))]
    pub(crate) fn add_family_name(&mut self, name: &str) {
        self.families.entry(name.to_lowercase()).or_insert_with(|| name.to_string());
    }

    /// First family of the list that exists, else the default family.
    pub fn resolve_family(&mut self, list: &[String]) -> String {
        #[cfg(feature = "system-fonts")]
        if let Some(c) = crate::sysfonts::resolve(self, list) {
            return c; // system-fonts: generic and OS family names
        }
        #[cfg(feature = "emoji")]
        if let Some(c) = crate::emoji::resolve(self, list) {
            return c; // emoji: `font-family: emoji`
        }
        for f in list {
            if let Some(c) = self.families.get(&f.to_lowercase()) {
                return c.clone();
            }
        }
        self.default_family.clone()
    }

    /// The font's natural line-height ratio ((ascent + descent + line gap) / em).
    pub fn natural_ratio(&mut self, family: &str, weight: u16, italic: bool) -> f32 {
        let q = fontdb::Query {
            families: &[Family::Name(family)],
            weight: Weight(weight),
            style: if italic { FontStyle::Italic } else { FontStyle::Normal },
            ..Default::default()
        };
        let Some(id) = self.fs.db().query(&q) else { return 1.2 };
        if let Some(r) = self.ratios.get(&id) {
            return *r;
        }
        let ratio = self
            .fs
            .get_font(id, Weight(weight))
            .map(|f| {
                let m = f.as_swash().metrics(&[]);
                let upm = m.units_per_em as f32;
                if upm > 0.0 { (m.ascent + m.descent + m.leading) / upm } else { 1.2 }
            })
            .unwrap_or(1.2);
        self.ratios.insert(id, ratio);
        ratio
    }

    /// (underline offset, strikeout offset, stroke size) in em units; offsets are positive above the baseline.
    pub fn deco_metrics(&mut self, family: &str, weight: u16, italic: bool) -> (f32, f32, f32) {
        let q = fontdb::Query {
            families: &[Family::Name(family)],
            weight: Weight(weight),
            style: if italic { FontStyle::Italic } else { FontStyle::Normal },
            ..Default::default()
        };
        let fallback = (-0.1, 0.3, 0.07);
        let Some(id) = self.fs.db().query(&q) else { return fallback };
        self.fs
            .get_font(id, Weight(weight))
            .map(|f| {
                let m = f.as_swash().metrics(&[]);
                let upm = m.units_per_em as f32;
                if upm <= 0.0 || m.stroke_size <= 0.0 {
                    return fallback;
                }
                (m.underline_offset / upm, m.strikeout_offset / upm, m.stroke_size / upm)
            })
            .unwrap_or(fallback)
    }

    /// emoji: rasterized glyph (color for COLR / bitmap strikes) at an exact pixel size.
    #[cfg(feature = "emoji")]
    pub(crate) fn glyph_image(&mut self, key: CacheKey) -> Option<cosmic_text::SwashImage> {
        self.swash.get_image_uncached(&mut self.fs, key)
    }

    /// Outline of a glyph in glyph space (y down, origin at the baseline), cached.
    pub fn glyph_path(&mut self, g: &LayoutGlyph) -> Option<Rc<tiny_skia::Path>> {
        let key = (g.font_id, g.glyph_id, g.font_size.to_bits(), g.font_weight.0);
        if let Some(p) = self.paths.get(&key) {
            return p.clone();
        }
        let (ck, _, _) = CacheKey::new(g.font_id, g.glyph_id, g.font_size, (0.0, 0.0), g.font_weight, CacheKeyFlags::DISABLE_HINTING);
        let path = self.swash.get_outline_commands(&mut self.fs, ck).and_then(|cmds| {
            let mut pb = tiny_skia::PathBuilder::new();
            for c in cmds {
                match *c {
                    Command::MoveTo(p) => pb.move_to(p.x, -p.y),
                    Command::LineTo(p) => pb.line_to(p.x, -p.y),
                    Command::QuadTo(c1, p) => pb.quad_to(c1.x, -c1.y, p.x, -p.y),
                    Command::CurveTo(c1, c2, p) => pb.cubic_to(c1.x, -c1.y, c2.x, -c2.y, p.x, -p.y),
                    Command::Close => pb.close(),
                }
            }
            pb.finish().map(Rc::new)
        });
        self.paths.insert(key, path.clone());
        path
    }
}

thread_local! {
    static ENGINES: RefCell<HashMap<u64, TextEngine>> = RefCell::new(HashMap::new());
}

fn fonts_key(fonts: &[FontInput]) -> u64 {
    // FNV-1a over names, weights and a sample of the data.
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |b: u8| {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    };
    for f in fonts {
        f.name.bytes().for_each(&mut mix);
        mix((f.weight & 0xff) as u8);
        mix((f.weight >> 8) as u8);
        mix(f.italic as u8);
        f.data.len().to_le_bytes().into_iter().for_each(&mut mix);
        let step = (f.data.len() / 4096).max(1);
        f.data.iter().step_by(step).for_each(|b| mix(*b));
    }
    h
}

/// Font bytes as the database should see them: WOFF2 is unwrapped to an sfnt when the `woff2` feature is on.
fn font_bytes(data: &Arc<Vec<u8>>) -> Arc<Vec<u8>> {
    #[cfg(feature = "woff2")]
    if data.starts_with(b"wOF2") {
        if let Some(sfnt) = crate::woff2::decode(data) {
            return Arc::new(sfnt); // woff2
        }
    }
    data.clone()
}

/// Runs `f` with a per-thread, cached text engine for this font set.
pub fn with_engine<R>(fonts: &[FontInput], f: impl FnOnce(&mut TextEngine) -> R) -> R {
    let key = fonts_key(fonts);
    ENGINES.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() > 4 && !map.contains_key(&key) {
            map.clear();
        }
        let eng = map.entry(key).or_insert_with(|| TextEngine::new(fonts));
        f(eng)
    })
}

// ---------------------------------------------------------------------------------------------
// Text blocks
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RunStyle {
    pub color: Rgba,
    pub family: String,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub deco: TextDeco,
    pub bg: Option<Rgba>,
    pub shadows: Rc<Vec<Shadow>>,
    /// textfx: stroke, decoration details, OpenType features.
    pub fx: crate::textfx::TextFx,
    #[cfg(feature = "text-extra")]
    pub tx2: Option<Rc<crate::textx::Tx2>>, // text-extra:
}

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub style: RunStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapMode {
    None,
    Word,
    WordOrGlyph,
    Glyph,
}

#[cfg_attr(feature = "multicol", derive(Clone))] // multicol: columns copy text boxes
pub struct TextBlock {
    pub runs: Vec<Run>,
    pub align: TextAlign,
    pub wrap: WrapMode,
    pub clamp: Option<usize>,
    pub ellipsis: bool,
    pub base_size: f32,
    pub base_line_height: f32,
    /// textfx: `text-wrap: balance`.
    pub balance: bool,
    /// `white-space: pre | pre-wrap`: spaces at the start of a line are content.
    pub keep_spaces: bool,
    balance_off: f32,
    buffer: Option<Buffer>,
}

impl TextBlock {
    pub fn new(runs: Vec<Run>, align: TextAlign, wrap: WrapMode, clamp: Option<usize>, ellipsis: bool, base_size: f32, base_line_height: f32) -> Self {
        TextBlock { runs, align, wrap, clamp, ellipsis, base_size, base_line_height, balance: false, keep_spaces: false, balance_off: 0.0, buffer: None }
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }

    #[cfg_attr(not(feature = "emoji"), allow(unused_variables))]
    fn build(&mut self, eng: &mut TextEngine) {
        #[cfg(feature = "emoji")]
        let emoji_fam = if self.runs.iter().any(|r| !r.text.is_ascii()) { crate::emoji::emoji_family(eng) } else { None };
        let mut buf = Buffer::new_empty(Metrics::new(self.base_size.max(1.0), self.base_line_height.max(1.0)));
        buf.set_wrap(match self.wrap {
            WrapMode::None => Wrap::None,
            WrapMode::Word => Wrap::Word,
            WrapMode::WordOrGlyph => Wrap::WordOrGlyph,
            WrapMode::Glyph => Wrap::Glyph,
        });
        let ell = match (self.clamp, self.ellipsis) {
            (Some(n), _) => Ellipsize::End(EllipsizeHeightLimit::Lines(n)),
            (None, true) => Ellipsize::End(EllipsizeHeightLimit::Lines(1)),
            _ => Ellipsize::None,
        };
        buf.set_ellipsize(ell);
        let align = match self.align {
            TextAlign::Left => None,
            TextAlign::Right => Some(Align::Right),
            TextAlign::Center => Some(Align::Center),
            TextAlign::Justify => Some(Align::Justified),
        };
        let default = Attrs::new();
        let spans: Vec<(&str, Attrs)> = self
            .runs
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let s = &r.style;
                let mut a = Attrs::new()
                    .family(Family::Name(&s.family))
                    .weight(Weight(s.weight))
                    .style(if s.italic { FontStyle::Italic } else { FontStyle::Normal })
                    .metadata(i)
                    .cache_key_flags(CacheKeyFlags::DISABLE_HINTING)
                    .metrics(Metrics::new(s.size.max(1.0), s.line_height.max(1.0)));
                if s.letter_spacing != 0.0 {
                    a = a.letter_spacing(s.letter_spacing / s.size.max(1.0));
                }
                if let Some(f) = s.fx.font_features() {
                    a = a.font_features(f);
                }
                (r.text.as_str(), a)
            })
            .collect();
        #[cfg(feature = "emoji")]
        let spans = match emoji_fam.as_deref() {
            Some(f) => crate::emoji::split_spans(spans, f), // emoji: route sequences to the color font
            None => spans,
        };
        buf.set_rich_text(spans, &default, Shaping::Advanced, align);
        self.buffer = Some(buf);
    }

    /// Lays the text out at `width` (None = unconstrained) and returns (max line width, total height).
    pub fn layout(&mut self, eng: &mut TextEngine, width: Option<f32>) -> (f32, f32) {
        #[cfg(feature = "system-fonts")]
        crate::sysfonts::before_layout(eng, &self.runs); // system-fonts: load OS fonts once non-ASCII text needs fallback
        if self.buffer.is_none() {
            self.build(eng);
        }
        let buf = self.buffer.as_mut().unwrap();
        buf.set_size(width, None);
        buf.shape_until_scroll(&mut eng.fs, false);
        self.balance_off = 0.0;
        if let (true, Some(w)) = (self.balance && self.clamp.is_none() && !self.ellipsis, width) {
            // textfx: text-wrap: balance, narrow the wrap width while the line count stays the same.
            let n = buf.layout_runs().count();
            if n > 1 && w.is_finite() {
                let (mut lo, mut hi) = (0.0f32, w);
                for _ in 0..9 {
                    let mid = (lo + hi) / 2.0;
                    buf.set_size(Some(mid), None);
                    buf.shape_until_scroll(&mut eng.fs, false);
                    if buf.layout_runs().count() <= n { hi = mid } else { lo = mid }
                }
                hi = hi.ceil().min(w);
                buf.set_size(Some(hi), None);
                buf.shape_until_scroll(&mut eng.fs, false);
                self.balance_off = match self.align {
                    TextAlign::Center => (w - hi) / 2.0,
                    TextAlign::Right => w - hi,
                    _ => 0.0,
                };
            }
        }
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        for run in buf.layout_runs() {
            w = w.max(run.line_w);
            h = h.max(run.line_top + run.line_height);
        }
        (w, h)
    }

    /// x offset of each of the first `len` bytes when the text stands on one line (after `layout`). Measuring with the same
    /// shaping that paints keeps font features, emoji runs and fallback fonts exactly in place. In text that runs from
    /// right to left the offsets still grow in reading order: they add up widths, they are not positions.
    pub fn offsets(&self, len: usize) -> Vec<f32> {
        let mut pos = vec![0.0f32; len + 1];
        for r in self.buffer.iter().flat_map(|b| b.layout_runs()) {
            if r.glyphs.iter().any(|g| g.level.is_rtl()) {
                let mut w = vec![0.0f32; len + 1]; // width that ends at each byte
                for g in r.glyphs {
                    let Some(seg) = r.text.get(g.start..g.end) else { continue };
                    let n = seg.chars().count().max(1) as f32;
                    for (bi, c) in seg.char_indices() {
                        w[g.start + bi + c.len_utf8()] += g.w / n;
                    }
                }
                let mut x = 0.0;
                for (p, w) in pos.iter_mut().zip(w) {
                    x += w;
                    *p = x;
                }
                continue;
            }
            for g in r.glyphs {
                let Some(seg) = r.text.get(g.start..g.end) else { continue };
                let n = seg.chars().count().max(1) as f32;
                for (k, (bi, _)) in seg.char_indices().enumerate() {
                    pos[g.start + bi] = g.x + g.w * k as f32 / n;
                }
                pos[g.end] = g.x + g.w;
            }
        }
        for i in 1..pos.len() {
            if pos[i] < pos[i - 1] {
                pos[i] = pos[i - 1];
            }
        }
        pos
    }

    /// Visits laid-out lines (after `layout`). Returns false when nothing is laid out.
    pub fn lines(&self) -> Vec<LineInfo<'_>> {
        let Some(buf) = self.buffer.as_ref() else { return vec![] };
        buf.layout_runs()
            .map(|r| {
                let lead = r.glyphs.iter().take_while(|g| !self.keep_spaces && r.text.get(g.start..g.end).is_some_and(|t| !t.is_empty() && t.chars().all(|c| c == ' '))).count();
                let shift: f32 = r.glyphs[..lead].iter().map(|g| g.w).sum();
                LineInfo { glyphs: &r.glyphs[lead..], x_shift: shift - self.balance_off, baseline: r.line_y, top: r.line_top, height: r.line_height, width: r.line_w - shift }
            })
            .collect()
    }
}

pub struct LineInfo<'a> {
    pub glyphs: &'a [LayoutGlyph],
    /// Subtract from every glyph x (leading collapsible spaces on wrapped/ellipsized lines are skipped).
    pub x_shift: f32,
    pub baseline: f32,
    pub top: f32,
    pub height: f32,
    pub width: f32,
}
