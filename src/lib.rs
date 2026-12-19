//! Sumi: render a subset of HTML + CSS straight to PNG.
//!
//! Pipeline: `html` (parse) -> `css` (stylesheets) -> `style` (cascade) -> `layout` (Taffy flexbox,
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

pub mod css;
pub mod gradient;
pub mod html;
pub mod img;
pub mod layout;
pub mod paint;
pub mod shadow;
pub mod style;
pub mod text;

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
}

impl Default for Options {
    fn default() -> Self {
        Options { css: String::new(), width: 1200.0, height: None, scale: 1.0, background: None, fonts: vec![] }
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
    let dom = html::parse(html_src);
    // <style> blocks first, then the css option.
    let mut css_src = String::new();
    for (id, node) in dom.nodes.iter().enumerate() {
        if matches!(&node.kind, html::NodeKind::Element { tag, .. } if tag == "style") {
            css_src.push_str(&dom.text_content(id));
            css_src.push('\n');
        }
    }
    css_src.push_str(&opts.css);
    let sheet = css::parse_stylesheet(&css_src);
    let root_style = style::Style { font_family: Rc::new(vec![eng.default_family.clone()]), ..style::Style::default() };
    let cx = style::StyleCtx { dom: &dom, sheet: &sheet, vw: opts.width, vh: opts.height.unwrap_or(630.0), root_style: root_style.clone() };
    let styles = style::compute_all(&cx);
    let bo = layout::BuildOptions {
        width: opts.width,
        height: opts.height,
        background: opts.background.as_deref().and_then(|b| css::parse_color(b, css::Rgba::BLACK)),
    };
    layout::build_and_layout(&dom, &styles, &root_style, eng, &bo)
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

/// Computed box tree as JSON (absolute CSS px coordinates). Useful for tests and debugging.
pub fn layout_json(html_src: &str, opts: &Options) -> serde_json::Value {
    let opts = opts.normalized();
    text::with_engine(&opts.fonts, |eng| build(html_src, &opts, eng).to_json())
}

/// Fast PNG encoding: fast deflate + `Sub` filter; fully opaque images are stored as RGB.
fn encode_png(pm: tiny_skia::Pixmap) -> Result<Vec<u8>, png::EncodingError> {
    let (w, h) = (pm.width(), pm.height());
    let rgba = pm.take_demultiplied();
    let opaque = rgba.chunks_exact(4).all(|p| p[3] == 255);
    let mut out = Vec::with_capacity(rgba.len() / 4);
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.set_filter(png::Filter::Sub);
    if opaque {
        enc.set_color(png::ColorType::Rgb);
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        enc.write_header()?.write_image_data(&rgb)?;
    } else {
        enc.set_color(png::ColorType::Rgba);
        enc.write_header()?.write_image_data(&rgba)?;
    }
    Ok(out)
}
