//! N-API bindings.

use crate::{FontInput, Options};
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
}

fn convert(o: Option<RenderOptions>) -> Options {
    let mut out = Options::default();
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
