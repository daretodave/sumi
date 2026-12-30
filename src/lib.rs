//! Sumi: render HTML + CSS straight to PNG (most static CSS; see the README for the supported list).
//!
//! Pipeline: `html` (parse) -> `css` (stylesheets) -> `style` (cascade) -> `layout` (Taffy flexbox and grid,
//! `text` measure callback) -> `paint` (tiny-skia) -> PNG.
//!
//! ```
//! let png = sumi::render_png(
//!     "<h1 style=\"color:tomato\">Hello</h1>",
//!     &sumi::Options { width: 400.0, height: Some(120.0), ..Default::default() },
//! )
//! .unwrap();
//! assert_eq!(&png[..4], b"\x89PNG");
//! ```
//!
//! Features: `bundled-font` (default, embeds Inter) and `node` (N-API bindings for the npm package).
//! Without `bundled-font` pass your own fonts in [`Options::fonts`].

pub mod anim;
pub mod clip;
pub mod atrules;
pub mod colors;
pub mod values;
pub mod bgclip;
pub mod borders;
pub mod transform3d;
pub mod css;
#[cfg(feature = "css-animation")]
pub mod cssanim; // css-animation: @keyframes sampled at `Options::time`
#[cfg(feature = "float")]
pub mod float; // float: CSS floats
#[cfg(feature = "css-extra")]
pub mod cssx; // css-extra: nesting, gradient color spaces
pub mod filter;
#[cfg(feature = "forms")]
pub mod forms; // forms: form controls and built-in widgets
pub mod fontface;
pub mod gifenc;
pub mod gradient;
pub mod grid;
pub mod html;
pub mod img;
pub mod layout;
pub mod mask;
#[cfg(feature = "multicol")]
pub mod multicol; // multicol: column layout and fragmentation
pub mod paint;
pub mod pseudo;
pub mod selectors;
pub mod shadow;
pub mod style;
pub mod svg; // svg: inline <svg> / data-URI svg renderer
pub mod svg_path;
pub mod text;
#[cfg(feature = "script")]
pub mod script; // script: optional inline JavaScript
pub mod textfx;
#[cfg(feature = "text-extra")]
pub mod textx; // text-extra
#[cfg(feature = "woff2")]
pub mod woff2;
#[cfg(feature = "emoji")]
pub mod emoji;
#[cfg(feature = "system-fonts")]
pub mod sysfonts;

#[cfg(feature = "node")]
mod node;

use std::rc::Rc;
pub use text::FontInput;

/// Render options (CSS px unless noted).
#[derive(Clone)]
pub struct Options {
    /// Extra stylesheet, applied after any `<style>` blocks in the HTML.
    pub css: String,
    pub width: f32,
    /// `None` = auto height.
    pub height: Option<f32>,
    /// Pixel ratio.
    pub scale: f32,
    /// CSS color painted behind everything (default: transparent).
    pub background: Option<String>,
    pub fonts: Vec<FontInput>,
    /// Browser semantics (UA stylesheet, block layout, inline formatting). Default `false` keeps the Satori-style model.
    pub standards: bool,
    /// Seconds at which CSS animations are sampled. `None`: animations are not applied (still renders); GIF/frames
    /// then sample frame `i` at `i / fps`. Needs the `css-animation` feature, ignored otherwise.
    pub time: Option<f32>,
    /// Run inline `<script>` elements before styling (needs the `script` cargo feature; ignored otherwise).
    pub scripts: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { css: String::new(), width: 1200.0, height: None, scale: 1.0, background: None, fonts: vec![], standards: false, time: None, scripts: false }
    }
}

impl Options {
    fn normalized(&self) -> Options {
        let clamp = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() && v > 0.0 { v.clamp(lo, hi) } else { d };
        Options {
            width: clamp(self.width, 16.0, 4000.0, 1200.0),
            height: self.height.map(|h| clamp(h, 16.0, 4000.0, 630.0)),
            scale: clamp(self.scale, 0.25, 4.0, 1.0),
            ..self.clone()
        }
    }
}

fn build(html_src: &str, opts: &Options, eng: &mut text::TextEngine) -> layout::LayoutTree {
    let mut dom = html::parse(html_src);
    #[cfg(feature = "script")]
    if opts.scripts {
        script::run(&mut dom, opts); // script: run inline scripts before styling
    }
    // flow: standards mode
    layout::standards::set_on(opts.standards);
    if opts.standards {
        layout::standards::normalize_dom(&mut dom);
    }
    // <style> blocks first, then the css option.
    let mut css_src = String::new();
    for (id, node) in dom.nodes.iter().enumerate() {
        if matches!(&node.kind, html::NodeKind::Element { tag, .. } if tag == "style") {
            css_src.push_str(&dom.text_content(id));
            css_src.push('\n');
        }
    }
    css_src.push_str(&opts.css);
    #[cfg(feature = "css-animation")]
    cssanim::begin(opts.time); // css-animation: keyframe registry + sampling time
    atrules::begin(opts.width, opts.height.unwrap_or(630.0), opts.scale); // values: media viewport
    fontface::register(&css_src, eng); // fontface: @font-face data: sources
    #[cfg(feature = "forms")]
    let css_src = forms::prepare_css(&css_src); // forms: ::placeholder and friends map onto synthetic parts
    let sheet = css::parse_stylesheet(&css_src);
    #[cfg(feature = "forms")]
    forms::expand(&mut dom, &sheet, opts.standards); // forms: controls become boxes with synthetic parts
    pseudo::expand(&mut dom, &sheet); // pseudo: ::before/::after boxes + counters
    svg::set_outer_sheet(&dom, &sheet); // svg: page CSS applies to inline <svg> descendants
    let root_style = style::Style { font_family: Rc::new(vec![eng.default_family.clone()]), ..style::Style::default() };
    let cx = style::StyleCtx { dom: &dom, sheet: &sheet, vw: opts.width, vh: opts.height.unwrap_or(630.0), root_style: root_style.clone() };
    let mut styles = style::compute_all(&cx);
    let bo = layout::BuildOptions {
        width: opts.width,
        height: opts.height,
        background: opts.background.as_deref().and_then(|b| css::parse_color(b, css::Rgba::BLACK)).or_else(|| pseudo::canvas_background(&dom, &styles)),
    };
    layout::split_inlines(&mut dom, &mut styles);
    layout::build_and_layout(&dom, &styles, &root_style, eng, &bo)
}

/// Remote `@font-face` URLs (from `<style>` blocks in `html` and from `css`) that Sumi cannot load itself; fetch them
/// and pass the bytes through [`Options::fonts`]. Embedded `data:` sources are loaded automatically.
pub fn font_face_urls(html_src: &str, css: &str) -> Vec<String> {
    fontface::remote_urls(html_src, css)
}

/// The build tier this binary was compiled as: "slim" (default), "full" or "max".
pub fn tier() -> &'static str {
    if cfg!(feature = "max") {
        "max"
    } else if cfg!(feature = "full") {
        "full"
    } else {
        "slim"
    }
}

/// The optional features compiled into this binary (empty for the slim build).
pub fn features() -> Vec<&'static str> {
    let mut v = vec![];
    macro_rules! f {
        ($($n:literal),*) => { $( if cfg!(feature = $n) { v.push($n); } )* };
    }
    f!("float", "table", "multicol", "css-animation", "text-extra", "woff2", "forms", "css-extra", "script", "emoji", "system-fonts", "hyphenation");
    v
}

/// Console output and script errors of the last render on this thread (`script` feature; needs `Options::scripts`).
#[cfg(feature = "script")]
pub fn script_log() -> serde_json::Value {
    script::log_json()
}

/// Renders HTML to PNG bytes.
pub fn render_png(html_src: &str, opts: &Options) -> Result<Vec<u8>, String> {
    let opts = opts.normalized();
    text::with_engine(&opts.fonts, |eng| {
        let mut tree = build(html_src, &opts, eng);
        if let Some(h) = opts.height {
            tree.height = h;
        }
        tree.width = opts.width;
        let pm = paint::render(&mut tree, eng, opts.scale).ok_or_else(|| "failed to allocate canvas".to_string())?;
        encode_png(pm).map_err(|e| e.to_string())
    })
}

/// How an animation is described: either explicit per-frame HTML or one templated document.
#[derive(Clone, Debug)]
pub struct AnimSpec {
    /// Explicit HTML per frame (placeholders are still evaluated). Overrides `frame_count`.
    pub frames: Option<Vec<String>>,
    pub frame_count: usize,
    pub fps: f64,
    pub looping: bool,
}

impl Default for AnimSpec {
    fn default() -> Self {
        AnimSpec { frames: None, frame_count: 24, fps: 12.0, looping: true }
    }
}

/// Raw RGBA (straight alpha) frames.
pub struct RawFrames {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: Vec<Vec<u8>>,
}

pub const GIF_MAX_SIDE: u32 = 1000;
pub const GIF_MAX_FRAMES: usize = 120;
pub const RAW_MAX_FRAMES: usize = 600;
/// Upper bound for the raw frame set returned to JS.
pub const RAW_MAX_BYTES: usize = 1 << 30;

/// Renders every frame inside one text-engine session (the font database is built once) and hands each
/// pixmap to `sink`. Frames whose filled html+css are identical to the previous frame are not re-rendered.
fn render_each(
    html_src: &str,
    opts: &Options,
    spec: &AnimSpec,
    max_frames: usize,
    mut sink: impl FnMut(usize, &tiny_skia::Pixmap) -> Result<(), String>,
) -> Result<usize, String> {
    let opts = opts.normalized();
    let n = match &spec.frames {
        Some(f) => {
            if f.is_empty() || f.len() > max_frames {
                return Err(format!("sumi: `frames` must contain 1..={max_frames} entries (got {})", f.len()));
            }
            f.len()
        }
        None => spec.frame_count.clamp(2, max_frames),
    };
    let fps = if spec.fps.is_finite() && spec.fps > 0.0 { spec.fps } else { 12.0 };
    // Evaluate all templates first so a bad expression fails before any rendering work.
    let mut filled: Vec<(String, String)> = Vec::with_capacity(n);
    for i in 0..n {
        let vars = anim::FrameVars::for_frame(i, n, fps);
        let h = anim::fill_frame(spec.frames.as_ref().map_or(html_src, |f| f[i].as_str()), &vars)?;
        let c = anim::fill_frame(&opts.css, &vars)?;
        filled.push((h, c));
    }
    // css-animation: without an explicit time, frame i samples the CSS animations at i / fps seconds
    #[cfg(feature = "css-animation")]
    let times: Vec<Option<f32>> = {
        let has = opts.time.is_none() && filled.iter().any(|(h, c)| cssanim::mentions_keyframes(h) || cssanim::mentions_keyframes(c));
        (0..n).map(|i| if has { Some((i as f64 / fps) as f32) } else { opts.time }).collect()
    };
    text::with_engine(&opts.fonts, |eng| {
        let mut last: Option<tiny_skia::Pixmap> = None;
        let mut size = (0, 0);
        for i in 0..n {
            #[allow(unused_mut)]
            let mut same = i > 0 && filled[i] == filled[i - 1];
            #[cfg(feature = "css-animation")]
            if i > 0 && times[i] != times[i - 1] {
                same = false;
            }
            if !same || last.is_none() {
                let mut o = opts.clone();
                #[cfg(feature = "css-animation")]
                {
                    o.time = times[i];
                }
                o.css = filled[i].1.clone();
                let mut tree = build(&filled[i].0, &o, eng);
                if let Some(h) = o.height {
                    tree.height = h;
                }
                tree.width = o.width;
                let pm = paint::render(&mut tree, eng, o.scale).ok_or_else(|| "failed to allocate canvas".to_string())?;
                if i == 0 {
                    size = (pm.width(), pm.height());
                } else if (pm.width(), pm.height()) != size {
                    return Err(format!(
                        "sumi: frame {i} is {}x{} but frame 0 is {}x{}; set `height` so every frame has the same size",
                        pm.width(),
                        pm.height(),
                        size.0,
                        size.1
                    ));
                }
                last = Some(pm);
            }
            sink(i, last.as_ref().expect("rendered"))?;
        }
        Ok(n)
    })
}

/// Renders an animated GIF. GIF has no alpha: frames are composited onto `background` (default white).
pub fn render_gif(html_src: &str, opts: &Options, spec: &AnimSpec) -> Result<Vec<u8>, String> {
    let mut opts = opts.clone();
    if opts.background.is_none() {
        opts.background = Some("#ffffff".into());
    }
    let delay = ((100.0 / spec.fps.clamp(1.0, 100.0)).round() as u16).max(1);
    let mut writer: Option<gifenc::GifWriter> = None;
    render_each(html_src, &opts, spec, GIF_MAX_FRAMES, |_, pm| {
        let (w, h) = (pm.width(), pm.height());
        if w > GIF_MAX_SIDE || h > GIF_MAX_SIDE {
            return Err(format!("sumi: GIF output is limited to {GIF_MAX_SIDE}px per side (frame is {w}x{h}); reduce width/height/scale"));
        }
        if writer.is_none() {
            writer = Some(gifenc::GifWriter::new(w, h, delay, spec.looping)?);
        }
        // Premultiplied RGBA over white: c + (255 - a).
        let rgb: Vec<u8> = pm
            .data()
            .chunks_exact(4)
            .flat_map(|p| {
                let k = 255 - p[3];
                [p[0].saturating_add(k), p[1].saturating_add(k), p[2].saturating_add(k)]
            })
            .collect();
        writer.as_mut().expect("writer").push(rgb)
    })?;
    writer.ok_or_else(|| "sumi: no frames rendered".to_string())?.finish()
}

/// Renders raw RGBA frames (straight alpha, `width * height * 4` bytes each), e.g. for piping to ffmpeg.
pub fn render_frames(html_src: &str, opts: &Options, spec: &AnimSpec) -> Result<RawFrames, String> {
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut size = (0, 0);
    let mut total = 0usize;
    let mut prev_i = usize::MAX;
    render_each(html_src, opts, spec, RAW_MAX_FRAMES, |i, pm| {
        size = (pm.width(), pm.height());
        total += pm.data().len();
        if total > RAW_MAX_BYTES {
            return Err("sumi: raw frames would exceed 1 GiB; lower the frame count, width/height or scale and render in chunks".into());
        }
        debug_assert!(prev_i == usize::MAX || prev_i + 1 == i);
        prev_i = i;
        frames.push(pm.clone().take_demultiplied());
        Ok(())
    })?;
    Ok(RawFrames { width: size.0, height: size.1, fps: spec.fps, frames })
}

/// Computed box tree as JSON (absolute CSS px coordinates). Useful for tests and debugging.
pub fn layout_json(html_src: &str, opts: &Options) -> serde_json::Value {
    let opts = opts.normalized();
    text::with_engine(&opts.fonts, |eng| {
        #[allow(unused_mut)]
        let mut v = build(html_src, &opts, eng).to_json();
        #[cfg(feature = "script")]
        if opts.scripts {
            v["scriptLog"] = script::log_json(); // script: console output and errors
        }
        v
    })
}

/// Fast PNG encoding: fast deflate + `Sub` filter; fully opaque images are stored as RGB.
fn encode_png(pm: tiny_skia::Pixmap) -> Result<Vec<u8>, png::EncodingError> {
    let (w, h) = (pm.width(), pm.height());
    // A fully opaque pixel has identical premultiplied and straight colour, so the common case (an OG card with a
    // background) skips the un-premultiply pass and copies RGB straight out of the pixmap.
    let opaque = pm.data().chunks_exact(4).all(|p| p[3] == 255);
    let mut out = Vec::with_capacity(w as usize * h as usize / 4);
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.set_filter(png::Filter::Sub);
    if opaque {
        enc.set_color(png::ColorType::Rgb);
        let mut rgb = vec![0u8; w as usize * h as usize * 3];
        for (d, p) in rgb.chunks_exact_mut(3).zip(pm.data().chunks_exact(4)) {
            d.copy_from_slice(&p[..3]);
        }
        enc.write_header()?.write_image_data(&rgb)?;
    } else {
        enc.set_color(png::ColorType::Rgba);
        let rgba = pm.take_demultiplied();
        enc.write_header()?.write_image_data(&rgba)?;
    }
    Ok(out)
}
