//! N-API bindings.

use crate::{AnimSpec, FontInput, Options};
use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::sync::Arc;

#[napi(object)]
pub struct FontOption {
    /// CSS family name this face is registered under.
    pub name: String,
    /// TTF/OTF bytes.
    pub data: Buffer,
    /// 100-900 (default 400).
    pub weight: Option<u32>,
    /// `"normal"` | `"italic"`.
    pub style: Option<String>,
}

#[napi(object)]
pub struct RenderOptions {
    /// Extra CSS, applied after `<style>` blocks in the HTML.
    pub css: Option<String>,
    /// Output width in CSS px (default 1200, clamped to 16..4000).
    pub width: Option<f64>,
    /// Output height in CSS px; omit for auto height.
    pub height: Option<f64>,
    /// Pixel ratio (default 1, clamped to 0.25..4).
    pub scale: Option<f64>,
    /// Background color painted behind the content (default transparent).
    pub background: Option<String>,
    /// Extra fonts. Inter 400/700 (+italic) is bundled.
    pub fonts: Option<Vec<FontOption>>,
    /// Browser semantics: UA stylesheet, block layout with margin collapsing, inline formatting. Default false.
    pub standards: Option<bool>,
    /// Seconds at which CSS animations are sampled (needs the `css-animation` build). Omit to show base styles.
    pub time: Option<f64>,
    /// Run inline `<script>` elements before layout (needs a build with the `script` feature; ignored otherwise).
    pub scripts: Option<bool>,
}

fn convert(o: Option<RenderOptions>) -> Options {
    convert_with(o, Options::default())
}

fn convert_with(o: Option<RenderOptions>, mut out: Options) -> Options {
    let Some(o) = o else { return out };
    if let Some(c) = o.css {
        out.css = c;
    }
    if let Some(w) = o.width {
        out.width = w as f32;
    }
    out.height = o.height.map(|h| h as f32);
    if let Some(s) = o.scale {
        out.scale = s as f32;
    }
    out.background = o.background;
    out.standards = o.standards.unwrap_or(false);
    out.time = o.time.map(|t| t as f32);
    out.scripts = o.scripts.unwrap_or(false);
    for f in o.fonts.unwrap_or_default() {
        out.fonts.push(FontInput {
            name: f.name,
            data: Arc::new(f.data.to_vec()),
            weight: f.weight.unwrap_or(400).clamp(1, 1000) as u16,
            italic: f.style.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("italic") || s.eq_ignore_ascii_case("oblique")),
        });
    }
    out
}

fn render_guarded(html: &str, opts: &Options) -> Result<Vec<u8>> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::render_png(html, opts))) {
        Ok(Ok(png)) => Ok(png),
        Ok(Err(e)) => Err(Error::from_reason(e)),
        Err(_) => Err(Error::from_reason("sumi: internal error while rendering")),
    }
}

/// Renders HTML+CSS to a PNG buffer (blocking).
#[napi(js_name = "renderSync")]
pub fn render_sync(html: String, options: Option<RenderOptions>) -> Result<Buffer> {
    let opts = convert(options);
    render_guarded(&html, &opts).map(Buffer::from)
}

pub struct RenderTask {
    html: String,
    opts: Options,
}

impl Task for RenderTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        render_guarded(&self.html, &self.opts)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

/// Renders HTML+CSS to a PNG buffer on the libuv threadpool.
#[napi(ts_return_type = "Promise<Buffer>")]
pub fn render(html: String, options: Option<RenderOptions>) -> AsyncTask<RenderTask> {
    AsyncTask::new(RenderTask { html, opts: convert(options) })
}

/// Computes the box tree (absolute CSS px) and returns it as a plain object.
#[napi]
pub fn layout(html: String, options: Option<RenderOptions>) -> Result<serde_json::Value> {
    let opts = convert(options);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::layout_json(&html, &opts)))
        .map_err(|_| Error::from_reason("sumi: internal error while computing layout"))
}

// ---------------------------------------------------------------------------------------------
// Animation
// ---------------------------------------------------------------------------------------------

/// Options for `renderGif` / `renderFrames`: everything `render` accepts plus the animation fields.
/// Per-frame placeholders `{{ expr }}` (variables `t i n s pi`, functions `sin cos abs round floor ceil sqrt
/// min max`) are evaluated in both `html` and `css`.
#[napi(object)]
pub struct AnimationOptions {
    /// Extra CSS, applied after `<style>` blocks in the HTML (may contain `{{ }}` placeholders).
    pub css: Option<String>,
    /// Output width in CSS px (default 600).
    pub width: Option<f64>,
    /// Output height in CSS px; omit for auto height (must then be identical for every frame).
    pub height: Option<f64>,
    /// Pixel ratio (default 1, clamped to 0.25..4).
    pub scale: Option<f64>,
    /// Background color. GIF has no alpha, so the default there is white; `renderFrames` defaults to transparent.
    pub background: Option<String>,
    /// Extra fonts. Inter 400/700 (+italic) is bundled.
    pub fonts: Option<Vec<FontOption>>,
    /// Browser semantics (see `RenderOptions.standards`).
    pub standards: Option<bool>,
    /// Sample CSS animations at this fixed time (seconds). Omit: frame `i` is sampled at `i / fps`.
    pub time: Option<f64>,
    /// Run inline `<script>` elements (see `RenderOptions.scripts`).
    pub scripts: Option<bool>,
    /// Explicit HTML per frame (GIF: 1..=120 entries, frames: 1..=600). Overrides `html` and `frameCount`.
    pub frames: Option<Vec<String>>,
    /// Frames to render from the templated `html` (default 24; GIF 2..=120, frames 2..=600).
    pub frame_count: Option<u32>,
    /// Frames per second (default 12; GIF 1..=50, frames 1..=240).
    pub fps: Option<f64>,
    /// GIF only: loop forever (default true).
    #[napi(js_name = "loop")]
    pub loop_: Option<bool>,
}

/// Raw RGBA frames, ready to pipe to ffmpeg (`-f rawvideo -pix_fmt rgba`).
#[napi(object)]
pub struct RawFrames {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// One `width * height * 4` byte RGBA (straight alpha) buffer per frame.
    pub frames: Vec<Buffer>,
}

struct AnimParams {
    opts: Options,
    spec: AnimSpec,
}

fn convert_anim(o: Option<AnimationOptions>, max_fps: f64) -> AnimParams {
    let base = Options { width: 600.0, ..Options::default() };
    let mut spec = AnimSpec::default();
    let Some(a) = o else { return AnimParams { opts: base, spec } };
    let r = RenderOptions { css: a.css, width: a.width, height: a.height, scale: a.scale, background: a.background, fonts: a.fonts, standards: a.standards, time: a.time };
    let r = RenderOptions { css: a.css, width: a.width, height: a.height, scale: a.scale, background: a.background, fonts: a.fonts, standards: a.standards, scripts: a.scripts };
    let opts = convert_with(Some(r), base);
    spec.frames = a.frames.filter(|f| !f.is_empty());
    if let Some(n) = a.frame_count {
        spec.frame_count = n as usize;
    }
    if let Some(f) = a.fps {
        spec.fps = if f.is_finite() && f > 0.0 { f.min(max_fps).max(1.0) } else { spec.fps };
    }
    spec.looping = a.loop_.unwrap_or(true);
    AnimParams { opts, spec }
}

fn guarded<T>(what: &str, f: impl FnOnce() -> std::result::Result<T, String>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(Error::from_reason(e)),
        Err(_) => Err(Error::from_reason(format!("sumi: internal error while rendering {what}"))),
    }
}

fn gif_guarded(html: &str, p: &AnimParams) -> Result<Vec<u8>> {
    guarded("GIF", || crate::render_gif(html, &p.opts, &p.spec))
}

fn frames_guarded(html: &str, p: &AnimParams) -> Result<crate::RawFrames> {
    guarded("frames", || crate::render_frames(html, &p.opts, &p.spec))
}

fn to_js_frames(r: crate::RawFrames) -> RawFrames {
    RawFrames { width: r.width, height: r.height, fps: r.fps, frames: r.frames.into_iter().map(Buffer::from).collect() }
}

/// Renders an animated GIF (blocking). Max 1000px per side, 120 frames.
#[napi(js_name = "renderGifSync")]
pub fn render_gif_sync(html: String, options: Option<AnimationOptions>) -> Result<Buffer> {
    let p = convert_anim(options, 50.0);
    gif_guarded(&html, &p).map(Buffer::from)
}

pub struct GifTask {
    html: String,
    p: AnimParams,
}

impl Task for GifTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        gif_guarded(&self.html, &self.p)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

/// Renders an animated GIF on the libuv threadpool.
#[napi(js_name = "renderGif", ts_return_type = "Promise<Buffer>")]
pub fn render_gif(html: String, options: Option<AnimationOptions>) -> AsyncTask<GifTask> {
    AsyncTask::new(GifTask { html, p: convert_anim(options, 50.0) })
}

/// Renders raw RGBA frames (blocking), for piping to ffmpeg.
#[napi(js_name = "renderFramesSync")]
pub fn render_frames_sync(html: String, options: Option<AnimationOptions>) -> Result<RawFrames> {
    let p = convert_anim(options, 240.0);
    frames_guarded(&html, &p).map(to_js_frames)
}

pub struct FramesTask {
    html: String,
    p: AnimParams,
}

impl Task for FramesTask {
    type Output = crate::RawFrames;
    type JsValue = RawFrames;

    fn compute(&mut self) -> Result<Self::Output> {
        frames_guarded(&self.html, &self.p)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(to_js_frames(output))
    }
}

/// Renders raw RGBA frames on the libuv threadpool.
#[napi(js_name = "renderFrames", ts_return_type = "Promise<RawFrames>")]
pub fn render_frames(html: String, options: Option<AnimationOptions>) -> AsyncTask<FramesTask> {
    AsyncTask::new(FramesTask { html, p: convert_anim(options, 240.0) })
}

/// Remote `@font-face` URLs found in the `<style>` blocks of `html` and in `css`, which Sumi never fetches itself.
/// Fetch them and pass the bytes through the `fonts` render option.
#[napi(js_name = "fontFaceUrls")]
pub fn font_face_urls(html: String, css: Option<String>) -> Vec<String> {
    crate::font_face_urls(&html, css.as_deref().unwrap_or(""))
}
