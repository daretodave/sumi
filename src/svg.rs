//! A small SVG renderer (own implementation from the SVG 1.1/2 + CSS specs) that paints onto a tiny-skia pixmap.
//!
//! Inline `<svg>` elements, `<img src="data:image/svg+xml,...">` and `background-image: url(data:image/svg+xml,...)` all end
//! up as an [`SvgDoc`]: a compact copy of the element tree with the CSS cascade already folded into each element's attribute map
//! (presentation attributes < stylesheet rules < `style` attribute).

use crate::css::{self, Declaration, Rgba, Stylesheet};
use crate::html::{Dom, NodeId, NodeKind};
use crate::svg_path::{parse_numbers, parse_path, parse_transform};
use crate::text::{Run, RunStyle, TextBlock, TextEngine, WrapMode};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, MaskType, Paint, Path,
    PathBuilder, Pattern, Pixmap, PixmapPaint, RadialGradient, Rect, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

// ---------------------------------------------------------------------------------------------
// Document model
// ---------------------------------------------------------------------------------------------

pub struct SNode {
    pub tag: String,
    pub attrs: HashMap<String, String>,
    pub children: Vec<SChild>,
}

pub enum SChild {
    El(usize),
    Text(String),
}

pub struct SvgDoc {
    pub nodes: Vec<SNode>,
    pub root: usize,
    ids: HashMap<String, usize>,
    pub view_box: Option<[f32; 4]>,
}

thread_local! {
    static OUTER: RefCell<Option<Rc<Stylesheet>>> = const { RefCell::new(None) };
    static URI_CACHE: RefCell<HashMap<String, Option<Rc<SvgDoc>>>> = RefCell::new(HashMap::new());
}

/// Remembers the page stylesheet so inline `<svg>` descendants can be matched against it. Cheap when the page has no svg.
pub fn set_outer_sheet(dom: &Dom, sheet: &Stylesheet) {
    let has = dom.nodes.iter().any(|n| matches!(&n.kind, NodeKind::Element { tag, .. } if tag == "svg"));
    OUTER.with(|o| *o.borrow_mut() = if has { Some(Rc::new(sheet.clone())) } else { None });
}

fn parse_vb(s: &str) -> Option<[f32; 4]> {
    let v = parse_numbers(s);
    (v.len() == 4 && v[2] > 0.0 && v[3] > 0.0).then(|| [v[0], v[1], v[2], v[3]])
}

impl SvgDoc {
    /// Copies the subtree rooted at `root` (an `<svg>` element), applying `sheet` (may be `None`) to every element.
    pub fn from_dom(dom: &Dom, root: NodeId, sheet: Option<&Stylesheet>) -> SvgDoc {
        let mut doc = SvgDoc { nodes: vec![], root: 0, ids: HashMap::new(), view_box: None };
        doc.copy(dom, root, sheet);
        doc.view_box = doc.nodes[0].attrs.get("viewbox").and_then(|v| parse_vb(v));
        doc
    }

    fn copy(&mut self, dom: &Dom, id: NodeId, sheet: Option<&Stylesheet>) -> usize {
        let NodeKind::Element { tag, attrs } = &dom.nodes[id].kind else { return 0 };
        let mut a = attrs.clone();
        let mut ds: Vec<(bool, u32, usize, Declaration)> = vec![];
        if let Some(sh) = sheet {
            for r in &sh.rules {
                if css::selector_matches(&r.selector, dom, id) {
                    for d in r.decls.iter() {
                        ds.push((d.important, r.selector.specificity + 1, 1000 + r.order, d.clone()));
                    }
                }
            }
        }
        if let Some(st) = attrs.get("style") {
            for (i, d) in css::parse_declarations(st).into_iter().enumerate() {
                ds.push((d.important, 100_000, i, d));
            }
        }
        ds.sort_by_key(|(imp, spec, ord, _)| (*imp, *spec, *ord));
        for (_, _, _, d) in ds {
            a.insert(d.name, d.value);
        }
        #[cfg(feature = "css-animation")]
        crate::cssanim::apply_attrs(&mut a); // css-animation: keyframe values for svg descendants
        let idx = self.nodes.len();
        if let Some(i) = a.get("id") {
            self.ids.entry(i.clone()).or_insert(idx);
        }
        self.nodes.push(SNode { tag: tag.clone(), attrs: a, children: vec![] });
        for &c in &dom.nodes[id].children {
            match &dom.nodes[c].kind {
                NodeKind::Element { .. } => {
                    let ci = self.copy(dom, c, sheet);
                    self.nodes[idx].children.push(SChild::El(ci));
                }
                NodeKind::Text(t) => self.nodes[idx].children.push(SChild::Text(t.clone())),
                _ => {}
            }
        }
        idx
    }

    /// Parses a standalone SVG document string (the content of an `.svg` file / data URI).
    pub fn from_str(src: &str) -> Option<SvgDoc> {
        let cleaned = src.replace("<![CDATA[", "").replace("]]>", "");
        let dom = crate::html::parse(&cleaned);
        let root = (0..dom.nodes.len()).find(|&i| dom.tag(i) == Some("svg"))?;
        let mut css_src = String::new();
        for (i, n) in dom.nodes.iter().enumerate() {
            if matches!(&n.kind, NodeKind::Element { tag, .. } if tag == "style") {
                css_src.push_str(&dom.text_content(i));
                css_src.push('\n');
            }
        }
        let sheet = css::parse_stylesheet(&css_src);
        Some(SvgDoc::from_dom(&dom, root, Some(&sheet)))
    }

    /// Outer sheet aware constructor used for inline `<svg>` elements of the page.
    pub fn from_inline(dom: &Dom, root: NodeId) -> SvgDoc {
        OUTER.with(|o| SvgDoc::from_dom(dom, root, o.borrow().as_deref()))
    }

    fn attr(&self, id: usize, k: &str) -> Option<&str> {
        self.nodes[id].attrs.get(k).map(|s| s.trim()).filter(|s| !s.is_empty())
    }

    /// Intrinsic (width, height, aspect ratio) of the outermost element; `None` parts are "auto".
    pub fn intrinsic(&self) -> (Option<f32>, Option<f32>, Option<f32>) {
        let num = |k: &str| {
            let v = self.attr(self.root, k)?;
            if v.ends_with('%') {
                return None;
            }
            abs_len(v, 16.0)
        };
        let (w, h) = (num("width"), num("height"));
        let vb_ratio = self.view_box.map(|v| v[2] / v[3]);
        let ratio = match (w, h) {
            (Some(w), Some(h)) if h > 0.0 => Some(w / h),
            _ => vb_ratio,
        };
        match (w, h, ratio) {
            (Some(w), None, Some(r)) => (Some(w), Some(w / r), ratio),
            (None, Some(h), Some(r)) => (Some(h * r), Some(h), ratio),
            _ => (w, h, ratio),
        }
    }

    /// Size used when the document is a CSS image with no other size information (e.g. `background-image`).
    pub fn default_size(&self) -> (f32, f32) {
        match self.intrinsic() {
            (Some(w), Some(h), _) => (w, h),
            (_, _, Some(r)) => (300.0, 300.0 / r),
            _ => (300.0, 150.0),
        }
    }
}

/// `data:image/svg+xml` URI -> parsed document (cached per thread).
pub fn load_data_uri(src: &str) -> Option<Rc<SvgDoc>> {
    let t = src.trim_start();
    if !t.starts_with("data:") || !t[..t.len().min(40)].to_ascii_lowercase().contains("svg") {
        return None;
    }
    if let Some(c) = URI_CACHE.with(|c| c.borrow().get(src).cloned()) {
        return c;
    }
    let doc = crate::img::data_uri_bytes(src)
        .filter(|(mime, _)| mime.contains("svg"))
        .and_then(|(_, bytes)| SvgDoc::from_str(&String::from_utf8_lossy(&bytes)))
        .map(Rc::new);
    URI_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 64 {
            c.clear();
        }
        c.insert(src.to_string(), doc.clone());
    });
    doc
}

// ---------------------------------------------------------------------------------------------
// Lengths, colors, paints
// ---------------------------------------------------------------------------------------------

/// Absolute length (no % / em relative to anything but `fs`).
fn abs_len(s: &str, fs: f32) -> Option<f32> {
    let s = s.trim();
    let end = s.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E' || c == '%').unwrap_or(s.len());
    // `1em` has an e: handle unit suffixes carefully.
    let (num, unit) = split_unit(s, end);
    let v: f32 = num.trim().parse().ok()?;
    Some(match unit {
        "" | "px" => v,
        "em" => v * fs,
        "rem" => v * 16.0,
        "ex" => v * fs * 0.5,
        "pt" => v * 4.0 / 3.0,
        "pc" => v * 16.0,
        "mm" => v * 96.0 / 25.4,
        "cm" => v * 96.0 / 2.54,
        "in" => v * 96.0,
        _ => return None,
    })
}

fn split_unit(s: &str, _hint: usize) -> (&str, &str) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let ok = c.is_ascii_digit() || c == b'.' || c == b'+' || c == b'-' || ((c == b'e' || c == b'E') && i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == b'-' || b[i + 1] == b'+'));
        if !ok {
            break;
        }
        i += 1;
    }
    (&s[..i], s[i..].trim())
}

#[derive(Clone, Debug)]
enum PaintSrc {
    None,
    Cur,
    Color(Rgba),
    Url(String, Box<PaintSrc>),
}

fn parse_paint(v: &str, cur: Rgba) -> Option<PaintSrc> {
    let v = v.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(PaintSrc::None);
    }
    if v.eq_ignore_ascii_case("currentcolor") {
        return Some(PaintSrc::Cur);
    }
    if let Some(rest) = v.strip_prefix("url(") {
        let close = rest.find(')')?;
        let id = rest[..close].trim().trim_matches(|c| c == '"' || c == '\'').trim_start_matches('#').to_string();
        let fb = rest[close + 1..].trim();
        let fallback = if fb.is_empty() { PaintSrc::None } else { parse_paint(fb, cur).unwrap_or(PaintSrc::None) };
        return Some(PaintSrc::Url(id, Box::new(fallback)));
    }
    css::parse_color(v, cur).map(PaintSrc::Color)
}

#[derive(Clone)]
struct Props {
    fill: PaintSrc,
    fill_op: f32,
    fill_rule: FillRule,
    stroke: PaintSrc,
    stroke_op: f32,
    sw: f32,
    cap: LineCap,
    join: LineJoin,
    miter: f32,
    dash: Vec<f32>,
    dash_off: f32,
    color: Rgba,
    clip_rule: FillRule,
    visible: bool,
    fs: f32,
    family: Vec<String>,
    weight: u16,
    italic: bool,
    ls: f32,
    anchor: u8,
}

/// Inherited context supplied by the host (the surrounding HTML element).
pub struct Base {
    pub color: Rgba,
    pub font_size: f32,
    pub family: Vec<String>,
    pub weight: u16,
}

impl Base {
    pub fn from_style(s: &crate::style::Style) -> Base {
        Base { color: s.color, font_size: s.font_size, family: (*s.font_family).clone(), weight: s.font_weight }
    }
    pub fn standalone() -> Base {
        Base { color: Rgba::BLACK, font_size: 16.0, family: vec![], weight: 400 }
    }
}

fn solid_color(c: Rgba, op: f32) -> Color {
    c.with_alpha_mul(op).to_skia()
}

enum Fill {
    Solid(Color),
    Shader(Shader<'static>),
    Tile(Pixmap, Transform, f32),
}

fn paint_of(f: &Fill) -> Paint<'_> {
    let shader = match f {
        Fill::Solid(c) => Shader::SolidColor(*c),
        Fill::Shader(s) => s.clone(),
        Fill::Tile(pm, t, op) => Pattern::new(pm.as_ref(), SpreadMode::Repeat, FilterQuality::Bilinear, *op, *t),
    };
    Paint { shader, anti_alias: true, ..Paint::default() }
}

fn rect_of(b: Rect) -> (f32, f32, f32, f32) {
    (b.left(), b.top(), b.width(), b.height())
}

fn mat_mul(a: Transform, b: Transform) -> Transform {
    a.pre_concat(b)
}

fn transform_rect(ts: Transform, r: (f32, f32, f32, f32)) -> Option<Rect> {
    let mut pts = [
        tiny_skia::Point::from_xy(r.0, r.1),
        tiny_skia::Point::from_xy(r.0 + r.2, r.1),
        tiny_skia::Point::from_xy(r.0, r.1 + r.3),
        tiny_skia::Point::from_xy(r.0 + r.2, r.1 + r.3),
    ];
    ts.map_points(&mut pts);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rect::from_ltrb(x0, y0, x1, y1)
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)).map(PathBuilder::from_rect)
}

fn rrect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Option<Path> {
    if rx <= 0.0 || ry <= 0.0 {
        return rect_path(x, y, w, h);
    }
    const K: f32 = 0.552_284_75;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rx, y);
    pb.line_to(x + w - rx, y);
    pb.cubic_to(x + w - rx + K * rx, y, x + w, y + ry - K * ry, x + w, y + ry);
    pb.line_to(x + w, y + h - ry);
    pb.cubic_to(x + w, y + h - ry + K * ry, x + w - rx + K * rx, y + h, x + w - rx, y + h);
    pb.line_to(x + rx, y + h);
    pb.cubic_to(x + rx - K * rx, y + h, x, y + h - ry + K * ry, x, y + h - ry);
    pb.line_to(x, y + ry);
    pb.cubic_to(x, y + ry - K * ry, x + rx - K * rx, y, x + rx, y);
    pb.close();
    pb.finish()
}

/// Ellipse starting at 3 o'clock, clockwise (matters for dashes).
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    const K: f32 = 0.552_284_75;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + K * ry, cx + K * rx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - K * rx, cy + ry, cx - rx, cy + K * ry, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - K * ry, cx - K * rx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + K * rx, cy - ry, cx + rx, cy - K * ry, cx + rx, cy);
    pb.close();
    pb.finish()
}

/// (transform, ...) for viewBox + preserveAspectRatio mapping into a `w` x `h` viewport at the origin.
fn view_transform(vb: [f32; 4], par: &str, w: f32, h: f32) -> Transform {
    let toks: Vec<&str> = par.split_whitespace().filter(|t| *t != "defer").collect();
    let align = toks.first().copied().unwrap_or("xMidYMid");
    let slice = toks.get(1).copied() == Some("slice");
    let (sx, sy) = (w / vb[2], h / vb[3]);
    if align == "none" {
        return Transform::from_scale(sx, sy).post_translate(0.0, 0.0).pre_translate(-vb[0], -vb[1]);
    }
    let s = if slice { sx.max(sy) } else { sx.min(sy) };
    let fx = if align.contains("xMin") { 0.0 } else if align.contains("xMax") { 1.0 } else { 0.5 };
    let fy = if align.contains("YMin") { 0.0 } else if align.contains("YMax") { 1.0 } else { 0.5 };
    let tx = (w - vb[2] * s) * fx;
    let ty = (h - vb[3] * s) * fy;
    Transform::from_translate(tx, ty).pre_scale(s, s).pre_translate(-vb[0], -vb[1])
}

fn clip_with_path(base: Option<&Mask>, path: &Path, ts: Transform, w: u32, h: u32) -> Option<Mask> {
    match base {
        Some(m) => {
            let mut m = m.clone();
            m.intersect_path(path, FillRule::Winding, true, ts);
            Some(m)
        }
        None => {
            let mut m = Mask::new(w, h)?;
            m.fill_path(path, FillRule::Winding, true, ts);
            Some(m)
        }
    }
}

fn mask_mul(a: &mut Mask, b: &Mask) {
    for (x, y) in a.data_mut().iter_mut().zip(b.data().iter()) {
        *x = ((*x as u32 * *y as u32 + 127) / 255) as u8;
    }
}

// ---------------------------------------------------------------------------------------------
// Renderer
// ---------------------------------------------------------------------------------------------

struct R<'a> {
    doc: &'a SvgDoc,
    eng: &'a mut TextEngine,
    vp: (f32, f32),
    depth: u32,
    size: (u32, u32),
}

const NON_RENDERED: &[&str] = &[
    "defs", "symbol", "clippath", "mask", "marker", "pattern", "lineargradient", "radialgradient", "filter", "style", "title", "desc",
    "metadata", "script", "stop", "fe", "foreignobject",
];

fn href_of(n: &SNode) -> Option<&str> {
    n.attrs.get("href").or_else(|| n.attrs.get("xlink:href")).map(|s| s.trim())
}

fn url_ref(v: &str) -> Option<&str> {
    let v = v.trim();
    let r = v.strip_prefix("url(")?;
    let c = r.find(')')?;
    Some(r[..c].trim().trim_matches(|c| c == '"' || c == '\'').trim_start_matches('#'))
}

/// Paints `doc` into the content box `(cx, cy, cw, ch)` of the host.
pub fn paint_doc(doc: &SvgDoc, eng: &mut TextEngine, base: &Base, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, content: (f32, f32, f32, f32)) {
    let (cx, cy, cw, ch) = content;
    if cw <= 0.0 || ch <= 0.0 {
        return;
    }
    let mut r = R { doc, eng, vp: (cw, ch), depth: 0, size: (target.width(), target.height()) };
    let t0 = ts.pre_translate(cx, cy);
    let par = doc.attr(doc.root, "preserveaspectratio").unwrap_or("xMidYMid");
    let (vbt, vp) = match doc.view_box {
        Some(vb) => (view_transform(vb, par, cw, ch), (vb[2], vb[3])),
        None => (Transform::identity(), (cw, ch)),
    };
    r.vp = vp;
    let Some(rp) = rect_path(0.0, 0.0, cw, ch) else { return };
    let clipm = clip_with_path(clip, &rp, t0, target.width(), target.height());
    let family: Vec<String> = base.family.clone();
    let props = Props {
        fill: PaintSrc::Color(Rgba::BLACK),
        fill_op: 1.0,
        fill_rule: FillRule::Winding,
        stroke: PaintSrc::None,
        stroke_op: 1.0,
        sw: 1.0,
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        miter: 4.0,
        dash: vec![],
        dash_off: 0.0,
        color: base.color,
        clip_rule: FillRule::Winding,
        visible: true,
        fs: base.font_size,
        family,
        weight: base.weight,
        italic: false,
        ls: 0.0,
        anchor: 0,
    };
    r.render_node(doc.root, target, t0.pre_concat(vbt), clipm.as_ref(), &props);
}

/// Rasterizes a standalone document at an exact pixel size (for CSS backgrounds).
pub fn rasterize(doc: &SvgDoc, eng: &mut TextEngine, w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w.max(1), h.max(1))?;
    paint_doc(doc, eng, &Base::standalone(), &mut pm, Transform::identity(), None, (0.0, 0.0, w as f32, h as f32));
    Some(pm)
}

impl R<'_> {
    fn get<'d>(&self, n: &'d SNode, k: &str) -> Option<&'d str> {
        n.attrs.get(k).map(|s| s.trim()).filter(|s| !s.is_empty() && *s != "inherit")
    }

    fn len(&self, s: &str, axis: u8, fs: f32) -> Option<f32> {
        let s = s.trim();
        if let Some(p) = s.strip_suffix('%') {
            let v: f32 = p.trim().parse().ok()?;
            let base = match axis {
                0 => self.vp.0,
                1 => self.vp.1,
                _ => ((self.vp.0 * self.vp.0 + self.vp.1 * self.vp.1) / 2.0).sqrt(),
            };
            return Some(v / 100.0 * base);
        }
        abs_len(s, fs)
    }

    fn lenp(&self, n: &SNode, k: &str, axis: u8, fs: f32, d: f32) -> f32 {
        self.get(n, k).and_then(|v| self.len(v, axis, fs)).unwrap_or(d)
    }

    fn opacity(v: Option<&str>) -> Option<f32> {
        let v = v?;
        let f = if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().ok()? / 100.0 } else { v.parse::<f32>().ok()? };
        Some(f.clamp(0.0, 1.0))
    }

    fn props_for(&self, n: &SNode, p: &Props) -> Props {
        let mut q = p.clone();
        if let Some(v) = self.get(n, "color") {
            if let Some(c) = css::parse_color(v, p.color) {
                q.color = c;
            }
        }
        if let Some(v) = self.get(n, "font-size") {
            let pf = p.fs;
            let v2 = match v {
                "smaller" => Some(pf / 1.2),
                "larger" => Some(pf * 1.2),
                _ => {
                    if let Some(pc) = v.strip_suffix('%') { pc.trim().parse::<f32>().ok().map(|x| x / 100.0 * pf) } else { abs_len(v, pf) }
                }
            };
            if let Some(x) = v2 {
                q.fs = x;
            }
        }
        if let Some(v) = self.get(n, "font-family") {
            q.family = v.split(',').map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string()).filter(|s| !s.is_empty()).collect();
        }
        if let Some(v) = self.get(n, "font-weight") {
            q.weight = match v {
                "normal" => 400,
                "bold" => 700,
                "lighter" => 300,
                "bolder" => 800,
                _ => v.parse::<f32>().map(|x| x as u16).unwrap_or(q.weight),
            };
        }
        if let Some(v) = self.get(n, "font-style") {
            q.italic = v == "italic" || v == "oblique";
        }
        if let Some(v) = self.get(n, "letter-spacing") {
            q.ls = if v == "normal" { 0.0 } else { abs_len(v, q.fs).unwrap_or(q.ls) };
        }
        if let Some(v) = self.get(n, "text-anchor") {
            q.anchor = match v {
                "middle" => 1,
                "end" => 2,
                _ => 0,
            };
        }
        if let Some(v) = self.get(n, "fill") {
            if let Some(pt) = parse_paint(v, q.color) {
                q.fill = pt;
            }
        }
        if let Some(v) = self.get(n, "stroke") {
            if let Some(pt) = parse_paint(v, q.color) {
                q.stroke = pt;
            }
        }
        if let Some(o) = Self::opacity(self.get(n, "fill-opacity")) {
            q.fill_op = o;
        }
        if let Some(o) = Self::opacity(self.get(n, "stroke-opacity")) {
            q.stroke_op = o;
        }
        let rule = |v: &str| if v == "evenodd" { FillRule::EvenOdd } else { FillRule::Winding };
        if let Some(v) = self.get(n, "fill-rule") {
            q.fill_rule = rule(v);
        }
        if let Some(v) = self.get(n, "clip-rule") {
            q.clip_rule = rule(v);
        }
        if let Some(v) = self.get(n, "stroke-width") {
            if let Some(x) = self.len(v, 2, q.fs) {
                q.sw = x.max(0.0);
            }
        }
        if let Some(v) = self.get(n, "stroke-linecap") {
            q.cap = match v {
                "round" => LineCap::Round,
                "square" => LineCap::Square,
                _ => LineCap::Butt,
            };
        }
        if let Some(v) = self.get(n, "stroke-linejoin") {
            q.join = match v {
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => LineJoin::Miter,
            };
        }
        if let Some(v) = self.get(n, "stroke-miterlimit") {
            if let Ok(x) = v.parse::<f32>() {
                q.miter = x.max(1.0);
            }
        }
        if let Some(v) = self.get(n, "stroke-dasharray") {
            if v == "none" {
                q.dash.clear();
            } else {
                let items: Vec<f32> = v.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).filter_map(|s| self.len(s, 2, q.fs)).collect();
                q.dash = if items.iter().any(|x| *x < 0.0) || items.iter().sum::<f32>() <= 0.0 { vec![] } else { items };
            }
        }
        if let Some(v) = self.get(n, "stroke-dashoffset") {
            if let Some(x) = self.len(v, 2, q.fs) {
                q.dash_off = x;
            }
        }
        if let Some(v) = self.get(n, "visibility") {
            q.visible = !(v == "hidden" || v == "collapse");
        }
        q
    }

    // ---- tree walk ---------------------------------------------------------------------------

    fn render_node(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, parent: &Props) {
        if self.depth > 40 {
            return;
        }
        let doc = self.doc;
        let n = &doc.nodes[id];
        let is_root = id == doc.root;
        if !is_root && NON_RENDERED.contains(&n.tag.as_str()) {
            return;
        }
        if self.get(n, "display") == Some("none") {
            return;
        }
        let props = self.props_for(n, parent);
        let mut local = ts;
        if !is_root {
            if let Some(t) = self.get(n, "transform").and_then(parse_transform) {
                local = mat_mul(ts, t);
            }
        }
        let opacity = Self::opacity(self.get(n, "opacity")).unwrap_or(1.0);
        let clip_ref = self.get(n, "clip-path").and_then(url_ref).filter(|r| doc.ids.contains_key(*r)).map(|s| s.to_string());
        let mask_ref = self.get(n, "mask").and_then(url_ref).filter(|r| doc.ids.contains_key(*r)).map(|s| s.to_string());
        let filter_ref = self.get(n, "filter").and_then(url_ref).filter(|r| doc.ids.contains_key(*r)).map(|s| s.to_string());
        if opacity >= 1.0 && mask_ref.is_none() && filter_ref.is_none() {
            if let Some(cr) = clip_ref {
                let bbox = self.bbox(id, &props);
                let Some(cm) = self.clip_mask(&cr, bbox, local) else { return };
                let mut m = cm;
                if let Some(c) = clip {
                    mask_mul(&mut m, c);
                }
                self.draw_content(id, target, local, Some(&m), &props);
            } else {
                self.draw_content(id, target, local, clip, &props);
            }
            return;
        }
        // Group compositing through an offscreen layer.
        let Some(mut layer) = Pixmap::new(target.width(), target.height()) else { return };
        self.draw_content(id, &mut layer, local, None, &props);
        let bbox = self.bbox(id, &props);
        if let Some(f) = &filter_ref {
            layer = self.apply_filter(f, layer, bbox, local, &props);
        }
        let mut m: Option<Mask> = clip.cloned();
        let and = |m: &mut Option<Mask>, o: Mask| match m {
            Some(x) => mask_mul(x, &o),
            None => *m = Some(o),
        };
        if let Some(cr) = &clip_ref {
            match self.clip_mask(cr, bbox, local) {
                Some(cm) => and(&mut m, cm),
                None => return,
            }
        }
        if let Some(mr) = &mask_ref {
            if let Some(mm) = self.mask_mask(mr, bbox, local, &props) {
                and(&mut m, mm);
            }
        }
        target.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint { opacity, ..PixmapPaint::default() }, Transform::identity(), m.as_ref());
    }

    fn draw_children(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        let doc = self.doc;
        self.depth += 1;
        for c in &doc.nodes[id].children {
            if let SChild::El(ci) = c {
                self.render_node(*ci, target, ts, clip, props);
            }
        }
        self.depth -= 1;
    }

    fn draw_content(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        let doc = self.doc;
        let n = &doc.nodes[id];
        match n.tag.as_str() {
            "g" | "a" | "switch" => self.draw_children(id, target, ts, clip, props),
            "svg" => {
                if id == doc.root {
                    self.draw_children(id, target, ts, clip, props);
                    return;
                }
                let (x, y) = (self.lenp(n, "x", 0, props.fs, 0.0), self.lenp(n, "y", 1, props.fs, 0.0));
                let w = self.lenp(n, "width", 0, props.fs, self.vp.0);
                let h = self.lenp(n, "height", 1, props.fs, self.vp.1);
                self.draw_viewport(id, target, ts, clip, props, x, y, w, h);
            }
            "use" => self.draw_use(id, target, ts, clip, props),
            "text" => self.draw_text(id, target, ts, clip, props),
            "image" => self.draw_image(id, target, ts, clip, props),
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" => self.draw_shape(id, target, ts, clip, props),
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_viewport(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props, x: f32, y: f32, w: f32, h: f32) {
        let doc = self.doc;
        let n = &doc.nodes[id];
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let vb = self.get(n, "viewbox").and_then(parse_vb);
        let par = self.get(n, "preserveaspectratio").unwrap_or("xMidYMid");
        let t = ts.pre_translate(x, y);
        let clipm = rect_path(0.0, 0.0, w, h).and_then(|p| clip_with_path(clip, &p, t, target.width(), target.height()));
        let inner = match vb {
            Some(v) => t.pre_concat(view_transform(v, par, w, h)),
            None => t,
        };
        let saved = self.vp;
        self.vp = vb.map(|v| (v[2], v[3])).unwrap_or((w, h));
        self.draw_children(id, target, inner, clipm.as_ref(), props);
        self.vp = saved;
    }

    fn draw_use(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        let doc = self.doc;
        let n = &doc.nodes[id];
        let Some(href) = href_of(n).and_then(|h| h.strip_prefix('#')) else { return };
        let Some(&tid) = doc.ids.get(href) else { return };
        let (x, y) = (self.lenp(n, "x", 0, props.fs, 0.0), self.lenp(n, "y", 1, props.fs, 0.0));
        let t = ts.pre_translate(x, y);
        let tn = &doc.nodes[tid];
        self.depth += 2;
        if tn.tag == "symbol" || tn.tag == "svg" {
            let tp = self.props_for(tn, props);
            let w = self.lenp(n, "width", 0, props.fs, self.get(tn, "width").and_then(|v| self.len(v, 0, props.fs)).unwrap_or(self.vp.0));
            let h = self.lenp(n, "height", 1, props.fs, self.get(tn, "height").and_then(|v| self.len(v, 1, props.fs)).unwrap_or(self.vp.1));
            self.draw_viewport(tid, target, t, clip, &tp, 0.0, 0.0, w, h);
        } else {
            self.render_node(tid, target, t, clip, props);
        }
        self.depth -= 2;
    }

    // ---- geometry ----------------------------------------------------------------------------

    fn shape_path(&self, n: &SNode, p: &Props) -> Option<Path> {
        let fs = p.fs;
        let l = |k: &str, axis: u8| self.lenp(n, k, axis, fs, 0.0);
        match n.tag.as_str() {
            "rect" => {
                let (x, y, w, h) = (l("x", 0), l("y", 1), l("width", 0), l("height", 1));
                if w <= 0.0 || h <= 0.0 {
                    return None;
                }
                let rxv = self.get(n, "rx").filter(|v| *v != "auto").and_then(|v| self.len(v, 0, fs));
                let ryv = self.get(n, "ry").filter(|v| *v != "auto").and_then(|v| self.len(v, 1, fs));
                let (rx, ry) = match (rxv, ryv) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, a),
                    (None, Some(b)) => (b, b),
                    _ => (0.0, 0.0),
                };
                rrect(x, y, w, h, rx.min(w / 2.0), ry.min(h / 2.0))
            }
            "circle" => {
                let r = l("r", 2);
                ellipse(l("cx", 0), l("cy", 1), r, r)
            }
            "ellipse" => {
                let (mut rx, mut ry) = (self.get(n, "rx").and_then(|v| self.len(v, 0, fs)), self.get(n, "ry").and_then(|v| self.len(v, 1, fs)));
                if rx.is_none() {
                    rx = ry;
                }
                if ry.is_none() {
                    ry = rx;
                }
                ellipse(l("cx", 0), l("cy", 1), rx?, ry?)
            }
            "line" => {
                let mut pb = PathBuilder::new();
                pb.move_to(l("x1", 0), l("y1", 1));
                pb.line_to(l("x2", 0), l("y2", 1));
                pb.finish()
            }
            "polyline" | "polygon" => {
                let pts = parse_numbers(self.get(n, "points")?);
                if pts.len() < 4 {
                    return None;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(pts[0], pts[1]);
                for c in pts[2..].chunks_exact(2) {
                    pb.line_to(c[0], c[1]);
                }
                if n.tag == "polygon" {
                    pb.close();
                }
                pb.finish()
            }
            "path" => parse_path(self.get(n, "d")?),
            _ => None,
        }
    }

    /// Fill bounding box of an element in its own user space (after its `transform` is *not* applied).
    fn bbox(&mut self, id: usize, props: &Props) -> Option<Rect> {
        let doc = self.doc;
        let n = &doc.nodes[id];
        let p = self.props_for(n, props);
        match n.tag.as_str() {
            "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "path" => self.shape_path(n, &p).map(|p| p.bounds()),
            "g" | "a" | "svg" | "switch" | "symbol" => {
                let mut acc: Option<Rect> = None;
                if self.depth > 20 {
                    return None;
                }
                self.depth += 1;
                for c in &n.children {
                    if let SChild::El(ci) = c {
                        let cn = &doc.nodes[*ci];
                        if NON_RENDERED.contains(&cn.tag.as_str()) || self.get(cn, "display") == Some("none") {
                            continue;
                        }
                        let Some(b) = self.bbox(*ci, &p) else { continue };
                        let b = match self.get(cn, "transform").and_then(parse_transform) {
                            Some(t) => transform_rect(t, rect_of(b)).unwrap_or(b),
                            None => b,
                        };
                        acc = Some(match acc {
                            Some(a) => Rect::from_ltrb(a.left().min(b.left()), a.top().min(b.top()), a.right().max(b.right()), a.bottom().max(b.bottom())).unwrap_or(a),
                            None => b,
                        });
                    }
                }
                self.depth -= 1;
                acc
            }
            "use" => {
                let href = href_of(n)?.strip_prefix('#')?;
                let tid = *doc.ids.get(href)?;
                let (x, y) = (self.lenp(n, "x", 0, p.fs, 0.0), self.lenp(n, "y", 1, p.fs, 0.0));
                if self.depth > 20 {
                    return None;
                }
                self.depth += 2;
                let b = self.bbox(tid, &p);
                self.depth -= 2;
                let b = b?;
                Rect::from_xywh(b.x() + x, b.y() + y, b.width(), b.height())
            }
            "image" | "foreignobject" => {
                let (x, y) = (self.lenp(n, "x", 0, p.fs, 0.0), self.lenp(n, "y", 1, p.fs, 0.0));
                Rect::from_xywh(x, y, self.lenp(n, "width", 0, p.fs, 0.0), self.lenp(n, "height", 1, p.fs, 0.0))
            }
            "text" => {
                let (x, y) = (self.lenp(n, "x", 0, p.fs, 0.0), self.lenp(n, "y", 1, p.fs, 0.0));
                let chars = doc.nodes[id].children.iter().map(|c| match c { SChild::Text(t) => t.trim().len(), _ => 4 }).sum::<usize>() as f32;
                Rect::from_xywh(x, y - p.fs, (chars * p.fs * 0.55).max(1.0), p.fs * 1.2)
            }
            _ => None,
        }
    }

    // ---- shapes ------------------------------------------------------------------------------

    fn draw_shape(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        let doc = self.doc;
        let n = &doc.nodes[id];
        if !props.visible {
            return;
        }
        let Some(path) = self.shape_path(n, props) else { return };
        let bb = path.bounds();
        if !matches!(props.fill, PaintSrc::None) {
            if let Some(f) = self.make_fill(&props.fill, props.fill_op, props, bb, ts) {
                target.fill_path(&path, &paint_of(&f), props.fill_rule, ts, clip);
            }
        }
        self.stroke_path(&path, target, ts, clip, props, bb);
    }

    fn stroke_path(&mut self, path: &Path, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props, bb: Rect) {
        if matches!(props.stroke, PaintSrc::None) || props.sw <= 0.0 {
            return;
        }
        let Some(f) = self.make_fill(&props.stroke, props.stroke_op, props, bb, ts) else { return };
        let mut st = Stroke { width: props.sw, miter_limit: props.miter, line_cap: props.cap, line_join: props.join, dash: None };
        if !props.dash.is_empty() {
            let mut d = props.dash.clone();
            if d.len() % 2 == 1 {
                d.extend_from_within(..);
            }
            st.dash = StrokeDash::new(d, props.dash_off);
        }
        target.stroke_path(path, &paint_of(&f), &st, ts, clip);
    }

    fn make_fill(&mut self, src: &PaintSrc, op: f32, props: &Props, bb: Rect, ts: Transform) -> Option<Fill> {
        match src {
            PaintSrc::None => None,
            PaintSrc::Cur => Some(Fill::Solid(solid_color(props.color, op))),
            PaintSrc::Color(c) => Some(Fill::Solid(solid_color(*c, op))),
            PaintSrc::Url(id, fb) => {
                let doc = self.doc;
                match doc.ids.get(id.as_str()) {
                    Some(&gid) => match doc.nodes[gid].tag.as_str() {
                        "lineargradient" | "radialgradient" => self.gradient(gid, bb, op, props),
                        "pattern" => self.pattern(gid, bb, op, props, ts),
                        _ => None,
                    },
                    None => self.make_fill(fb, op, props, bb, ts),
                }
            }
        }
    }

    // ---- gradients & patterns ----------------------------------------------------------------

    /// Attribute lookup following the `href` chain of gradients/patterns.
    fn chain_attr(&self, id: usize, k: &str) -> Option<&str> {
        let doc = self.doc;
        let mut cur = id;
        for _ in 0..10 {
            let n = &doc.nodes[cur];
            if let Some(v) = n.attrs.get(k).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                return Some(v);
            }
            cur = *doc.ids.get(href_of(n)?.strip_prefix('#')?)?;
        }
        None
    }

    fn chain_with<F: Fn(&SNode) -> bool>(&self, id: usize, f: F) -> Option<usize> {
        let doc = self.doc;
        let mut cur = id;
        for _ in 0..10 {
            let n = &doc.nodes[cur];
            if f(n) {
                return Some(cur);
            }
            cur = *doc.ids.get(href_of(n)?.strip_prefix('#')?)?;
        }
        None
    }

    fn gradient(&mut self, id: usize, bb: Rect, op: f32, props: &Props) -> Option<Fill> {
        let doc = self.doc;
        let radial = doc.nodes[id].tag == "radialgradient";
        let obb = self.chain_attr(id, "gradientunits") != Some("userSpaceOnUse");
        let bbmat = if obb {
            if bb.width() <= 0.0 || bb.height() <= 0.0 {
                return None;
            }
            Transform::from_row(bb.width(), 0.0, 0.0, bb.height(), bb.left(), bb.top())
        } else {
            Transform::identity()
        };
        let gt = self.chain_attr(id, "gradienttransform").and_then(parse_transform).unwrap_or_else(Transform::identity);
        let local = bbmat.pre_concat(gt);
        // stops
        let sid = self.chain_with(id, |n| n.children.iter().any(|c| matches!(c, SChild::El(i) if doc.nodes[*i].tag == "stop")))?;
        let mut stops: Vec<GradientStop> = vec![];
        let mut last = 0.0f32;
        let (mut first_col, mut last_col) = (Color::BLACK, Color::BLACK);
        for c in &doc.nodes[sid].children {
            let SChild::El(si) = c else { continue };
            let sn = &doc.nodes[*si];
            if sn.tag != "stop" {
                continue;
            }
            let off = self
                .get(sn, "offset")
                .and_then(|v| if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().ok().map(|x| x / 100.0) } else { v.parse::<f32>().ok() })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
                .max(last);
            last = off;
            let sp = self.props_for(sn, &Props { color: props.color, ..props.clone() });
            let mut col = self.get(sn, "stop-color").and_then(|v| css::parse_color(v, sp.color)).unwrap_or(Rgba::BLACK);
            let so = Self::opacity(self.get(sn, "stop-opacity")).unwrap_or(1.0);
            col = col.with_alpha_mul(so * op);
            if stops.is_empty() {
                first_col = col.to_skia();
            }
            last_col = col.to_skia();
            stops.push(GradientStop::new(off, col.to_skia()));
        }
        if stops.is_empty() {
            return None;
        }
        if stops.len() == 1 {
            return Some(Fill::Solid(first_col));
        }
        let mode = match self.chain_attr(id, "spreadmethod") {
            Some("reflect") => SpreadMode::Reflect,
            Some("repeat") => SpreadMode::Repeat,
            _ => SpreadMode::Pad,
        };
        let fs = props.fs;
        let coord = |r: &Self, k: &str, axis: u8, d: &str| -> f32 {
            let v = r.chain_attr(id, k).unwrap_or(d);
            if obb {
                if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().unwrap_or(0.0) / 100.0 } else { v.parse::<f32>().unwrap_or(0.0) }
            } else {
                r.len(v, axis, fs).unwrap_or(0.0)
            }
        };
        let lastc = last_col;
        let sh = if radial {
            let (cx, cy, r) = (coord(self, "cx", 0, "50%"), coord(self, "cy", 1, "50%"), coord(self, "r", 2, "50%"));
            let fx = if self.chain_attr(id, "fx").is_some() { coord(self, "fx", 0, "0") } else { cx };
            let fy = if self.chain_attr(id, "fy").is_some() { coord(self, "fy", 1, "0") } else { cy };
            let fr = if self.chain_attr(id, "fr").is_some() { coord(self, "fr", 2, "0") } else { 0.0 };
            if r <= 0.0 {
                return Some(Fill::Solid(lastc));
            }
            RadialGradient::new(tiny_skia::Point::from_xy(fx, fy), fr, tiny_skia::Point::from_xy(cx, cy), r, stops, mode, local)?
        } else {
            let (x1, y1, x2, y2) = (coord(self, "x1", 0, "0%"), coord(self, "y1", 1, "0%"), coord(self, "x2", 0, "100%"), coord(self, "y2", 1, "0%"));
            if x1 == x2 && y1 == y2 {
                return Some(Fill::Solid(lastc));
            }
            LinearGradient::new(tiny_skia::Point::from_xy(x1, y1), tiny_skia::Point::from_xy(x2, y2), stops, mode, local)?
        };
        Some(Fill::Shader(sh))
    }

    fn pattern(&mut self, id: usize, bb: Rect, op: f32, props: &Props, ts: Transform) -> Option<Fill> {
        let doc = self.doc;
        if self.depth > 6 {
            return None;
        }
        let obb = self.chain_attr(id, "patternunits") != Some("userSpaceOnUse");
        let cobb = self.chain_attr(id, "patterncontentunits") == Some("objectBoundingBox");
        let fs = props.fs;
        let dim = |r: &Self, k: &str, axis: u8, size: f32, origin: f32| -> f32 {
            let v = r.chain_attr(id, k).unwrap_or("0");
            if obb {
                let f = if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().unwrap_or(0.0) / 100.0 } else { v.parse::<f32>().unwrap_or(0.0) };
                origin + f * size
            } else {
                r.len(v, axis, fs).unwrap_or(0.0)
            }
        };
        let (bx, by, bw, bh) = rect_of(bb);
        if obb && (bw <= 0.0 || bh <= 0.0) {
            return None;
        }
        let px = dim(self, "x", 0, bw, bx);
        let py = dim(self, "y", 1, bh, by);
        let pw = if obb { dim(self, "width", 0, bw, 0.0) } else { dim(self, "width", 0, 0.0, 0.0) };
        let ph = if obb { dim(self, "height", 1, bh, 0.0) } else { dim(self, "height", 1, 0.0, 0.0) };
        if pw <= 0.0 || ph <= 0.0 {
            return None;
        }
        let pt = self.chain_attr(id, "patterntransform").and_then(parse_transform).unwrap_or_else(Transform::identity);
        let total = ts.pre_concat(pt);
        let sx = (total.sx * total.sx + total.ky * total.ky).sqrt().max(0.01);
        let sy = (total.kx * total.kx + total.sy * total.sy).sqrt().max(0.01);
        let tw = ((pw * sx).ceil() as u32).clamp(1, 2048);
        let th = ((ph * sy).ceil() as u32).clamp(1, 2048);
        let mut tile = Pixmap::new(tw, th)?;
        let cid = self.chain_with(id, |n| n.children.iter().any(|c| matches!(c, SChild::El(_))))?;
        let mut cts = Transform::from_scale(tw as f32 / pw, th as f32 / ph);
        let vb = self.chain_attr(id, "viewbox").and_then(parse_vb);
        if let Some(v) = vb {
            cts = cts.pre_concat(view_transform(v, self.chain_attr(id, "preserveaspectratio").unwrap_or("xMidYMid"), pw, ph));
        } else if cobb {
            cts = cts.pre_scale(bw, bh);
        }
        let saved = self.vp;
        self.depth += 3;
        let pp = Props { fill: PaintSrc::Color(Rgba::BLACK), stroke: PaintSrc::None, ..props.clone() };
        let ppn = self.props_for(&doc.nodes[cid], &pp);
        self.draw_children(cid, &mut tile, cts, None, &ppn);
        self.depth -= 3;
        self.vp = saved;
        let t = pt.pre_translate(px, py).pre_scale(pw / tw as f32, ph / th as f32);
        Some(Fill::Tile(tile, t, op))
    }

    // ---- clip / mask -------------------------------------------------------------------------

    fn clip_mask(&mut self, cid: &str, bb: Option<Rect>, ts: Transform) -> Option<Mask> {
        let doc = self.doc;
        let id = *doc.ids.get(cid)?;
        let cn = &doc.nodes[id];
        if cn.tag != "clippath" {
            return None;
        }
        let mut t = ts;
        if let Some(ct) = self.get(cn, "transform").and_then(parse_transform) {
            t = t.pre_concat(ct);
        }
        if self.get(cn, "clippathunits") == Some("objectBoundingBox") {
            let b = bb?;
            t = t.pre_concat(Transform::from_row(b.width(), 0.0, 0.0, b.height(), b.left(), b.top()));
        }
        let mut pm = Pixmap::new(self.size.0, self.size.1)?;
        let black = Paint { shader: Shader::SolidColor(Color::BLACK), anti_alias: true, ..Paint::default() };
        let base = Props {
            fill: PaintSrc::Color(Rgba::BLACK),
            fill_op: 1.0,
            fill_rule: FillRule::Winding,
            stroke: PaintSrc::None,
            stroke_op: 1.0,
            sw: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter: 4.0,
            dash: vec![],
            dash_off: 0.0,
            color: Rgba::BLACK,
            clip_rule: FillRule::Winding,
            visible: true,
            fs: 16.0,
            family: vec![],
            weight: 400,
            italic: false,
            ls: 0.0,
            anchor: 0,
        };
        for c in &cn.children {
            let SChild::El(ci) = c else { continue };
            let n = &doc.nodes[*ci];
            if self.get(n, "display") == Some("none") {
                continue;
            }
            let p = self.props_for(n, &base);
            let mut ct = t;
            if let Some(x) = self.get(n, "transform").and_then(parse_transform) {
                ct = ct.pre_concat(x);
            }
            if let Some(path) = self.shape_path(n, &p) {
                pm.fill_path(&path, &black, p.clip_rule, ct, None);
            } else if n.tag == "use" {
                if let Some(&tid) = href_of(n).and_then(|h| h.strip_prefix('#')).and_then(|h| doc.ids.get(h)) {
                    let tn = &doc.nodes[tid];
                    let tp = self.props_for(tn, &p);
                    let (x, y) = (self.lenp(n, "x", 0, 16.0, 0.0), self.lenp(n, "y", 1, 16.0, 0.0));
                    let mut ut = ct.pre_translate(x, y);
                    if let Some(x) = self.get(tn, "transform").and_then(parse_transform) {
                        ut = ut.pre_concat(x);
                    }
                    if let Some(path) = self.shape_path(tn, &tp) {
                        pm.fill_path(&path, &black, tp.clip_rule, ut, None);
                    }
                }
            }
        }
        Some(Mask::from_pixmap(pm.as_ref(), MaskType::Alpha))
    }

    fn mask_mask(&mut self, mid: &str, bb: Option<Rect>, ts: Transform, props: &Props) -> Option<Mask> {
        let doc = self.doc;
        let id = *doc.ids.get(mid)?;
        let mn = &doc.nodes[id];
        if mn.tag != "mask" || self.depth > 8 {
            return None;
        }
        let obb = self.get(mn, "maskunits") != Some("userSpaceOnUse");
        let cobb = self.get(mn, "maskcontentunits") == Some("objectBoundingBox");
        let b = bb.unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap());
        if (obb || cobb) && bb.is_none() {
            return None;
        }
        let fs = props.fs;
        let dim = |r: &Self, k: &str, axis: u8, d: f32, size: f32, origin: f32| -> f32 {
            match r.get(mn, k) {
                Some(v) if obb => origin + (if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().unwrap_or(0.0) / 100.0 } else { v.parse::<f32>().unwrap_or(d) }) * size,
                Some(v) => r.len(v, axis, fs).unwrap_or(0.0),
                None if obb => origin + d * size,
                None => match axis { 0 => d * r.vp.0, _ => d * r.vp.1 },
            }
        };
        let (x, y) = (dim(self, "x", 0, -0.1, b.width(), b.left()), dim(self, "y", 1, -0.1, b.height(), b.top()));
        let (w, h) = (dim(self, "width", 0, 1.2, b.width(), 0.0), dim(self, "height", 1, 1.2, b.height(), 0.0));
        let mut layer = Pixmap::new(self.size.0, self.size.1)?;
        let mut t = ts;
        if cobb {
            t = t.pre_concat(Transform::from_row(b.width(), 0.0, 0.0, b.height(), b.left(), b.top()));
        }
        let region = rect_path(x, y, w, h)?;
        let rm = clip_with_path(None, &region, ts, self.size.0, self.size.1)?;
        let pp = self.props_for(mn, props);
        self.depth += 3;
        self.draw_children(id, &mut layer, t, Some(&rm), &pp);
        self.depth -= 3;
        Some(Mask::from_pixmap(layer.as_ref(), MaskType::Luminance))
    }

    // ---- image -------------------------------------------------------------------------------

    fn draw_image(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        let doc = self.doc;
        let n = &doc.nodes[id];
        if !props.visible {
            return;
        }
        let Some(href) = href_of(n) else { return };
        let (x, y) = (self.lenp(n, "x", 0, props.fs, 0.0), self.lenp(n, "y", 1, props.fs, 0.0));
        let (mut w, mut h) = (self.lenp(n, "width", 0, props.fs, 0.0), self.lenp(n, "height", 1, props.fs, 0.0));
        let par = self.get(n, "preserveaspectratio").unwrap_or("xMidYMid");
        let sc = ((ts.sx * ts.sx + ts.ky * ts.ky).sqrt()).max(0.01);
        let (pm, iw, ih) = if let Some(sd) = load_data_uri(href) {
            let (dw, dh) = sd.default_size();
            if w <= 0.0 {
                w = dw;
            }
            if h <= 0.0 {
                h = dh;
            }
            let (pw, ph) = (((w * sc).ceil() as u32).clamp(1, 4096), ((h * sc).ceil() as u32).clamp(1, 4096));
            match rasterize(&sd, self.eng, pw, ph) {
                Some(p) => (p, pw as f32, ph as f32),
                None => return,
            }
        } else {
            let Some(d) = crate::img::decode_data_uri(href) else { return };
            if w <= 0.0 {
                w = d.w as f32;
            }
            if h <= 0.0 {
                h = d.h as f32;
            }
            let Some(p) = d.to_pixmap(Some((((w * sc).ceil() as u32).max(1), ((h * sc).ceil() as u32).max(1)))) else { return };
            let (a, b) = (p.width() as f32, p.height() as f32);
            (p, a, b)
        };
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // Fit the image (iw x ih, aspect only) into the x,y,w,h viewport.
        let vt = view_transform([0.0, 0.0, iw, ih], par, w, h);
        let local = Transform::from_translate(x, y).pre_concat(vt);
        let paint = Paint { shader: Pattern::new(pm.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, local), anti_alias: true, ..Paint::default() };
        let Some(rp) = rect_path(x, y, w, h) else { return };
        let clipm = if par.contains("slice") || true { Some(()) } else { None };
        let _ = clipm;
        target.fill_path(&rp, &paint, FillRule::Winding, ts, clip);
    }

    // ---- text --------------------------------------------------------------------------------

    fn draw_text(&mut self, id: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, props: &Props) {
        struct Seg {
            text: String,
            p: Props,
            x: Option<f32>,
            y: Option<f32>,
            dx: f32,
            dy: f32,
        }
        fn walk(r: &R, id: usize, p: &Props, segs: &mut Vec<Seg>, prev_space: &mut bool, depth: u32) {
            if depth > 8 {
                return;
            }
            let n = &r.doc.nodes[id];
            let first = |k: &str, axis: u8| r.get(n, k).and_then(|v| v.split(|c: char| c == ',' || c.is_whitespace()).find(|s| !s.is_empty())).and_then(|v| r.len(v, axis, p.fs));
            let (x, y) = (first("x", 0), first("y", 1));
            let (dx, dy) = (first("dx", 0).unwrap_or(0.0), first("dy", 1).unwrap_or(0.0));
            let mut pending = Some((x, y, dx, dy));
            for c in &n.children {
                match c {
                    SChild::Text(t) => {
                        let mut s = String::new();
                        for ch in t.chars() {
                            if ch.is_whitespace() {
                                if !*prev_space {
                                    s.push(' ');
                                    *prev_space = true;
                                }
                            } else {
                                s.push(ch);
                                *prev_space = false;
                            }
                        }
                        if s.is_empty() {
                            continue;
                        }
                        let (x, y, dx, dy) = pending.take().unwrap_or((None, None, 0.0, 0.0));
                        segs.push(Seg { text: s, p: p.clone(), x, y, dx, dy });
                    }
                    SChild::El(ci) => {
                        let cn = &r.doc.nodes[*ci];
                        if cn.tag == "tspan" || cn.tag == "a" || cn.tag == "textpath" {
                            if r.get(cn, "display") == Some("none") {
                                continue;
                            }
                            let cp = r.props_for(cn, p);
                            // carry the parent's pending position into the child
                            if let Some((px, py, pdx, pdy)) = pending.take() {
                                let (cx, cy) = (r.get(cn, "x").is_some(), r.get(cn, "y").is_some());
                                let _ = (cx, cy);
                                let mut tmp = vec![];
                                walk(r, *ci, &cp, &mut tmp, prev_space, depth + 1);
                                if let Some(f) = tmp.first_mut() {
                                    f.x = f.x.or(px);
                                    f.y = f.y.or(py);
                                    f.dx += pdx;
                                    f.dy += pdy;
                                }
                                segs.extend(tmp);
                            } else {
                                walk(r, *ci, &cp, segs, prev_space, depth + 1);
                            }
                        }
                    }
                }
            }
        }
        let doc = self.doc;
        let n = &doc.nodes[id];
        if !props.visible {
            return;
        }
        let mut segs: Vec<Seg> = vec![];
        let mut ps = true;
        walk(self, id, props, &mut segs, &mut ps, 0);
        if let Some(l) = segs.last_mut() {
            while l.text.ends_with(' ') {
                l.text.pop();
            }
        }
        segs.retain(|s| !s.text.is_empty());
        if segs.is_empty() {
            return;
        }
        // Layout every segment, then position chunks.
        struct Laid {
            block: TextBlock,
            p: Props,
            x: f32,
            y: f32,
            w: f32,
            baseline: f32,
        }
        let mut laid: Vec<Laid> = vec![];
        let (mut px, mut py) = (0.0f32, 0.0f32);
        let mut chunk_start = 0usize;
        let mut chunk_x0 = 0.0f32;
        let mut anchor = props.anchor;
        let finish_chunk = |laid: &mut Vec<Laid>, start: usize, x0: f32, anchor: u8| {
            let end = laid.last().map(|l| l.x + l.w).unwrap_or(x0);
            let total = end - x0;
            let shift = match anchor {
                1 => -total / 2.0,
                2 => -total,
                _ => 0.0,
            };
            for l in laid[start..].iter_mut() {
                l.x += shift;
            }
        };
        for s in &segs {
            let new_chunk = s.x.is_some() || s.y.is_some();
            if new_chunk && !laid.is_empty() {
                finish_chunk(&mut laid, chunk_start, chunk_x0, anchor);
                chunk_start = laid.len();
            }
            if let Some(x) = s.x {
                px = x;
            } else if laid.is_empty() {
                px = 0.0;
            }
            if let Some(y) = s.y {
                py = y;
            }
            px += s.dx;
            py += s.dy;
            if laid.len() == chunk_start {
                chunk_x0 = px;
                anchor = s.p.anchor;
            }
            let family = self.eng.resolve_family(&s.p.family);
            let rs = RunStyle {
                color: Rgba::BLACK,
                family,
                size: s.p.fs.max(1.0),
                weight: s.p.weight,
                italic: s.p.italic,
                letter_spacing: s.p.ls,
                line_height: s.p.fs.max(1.0) * 1.2,
                deco: Default::default(),
                bg: None,
                shadows: Rc::new(vec![]),
                fx: Default::default(), // textfx: field added by the text work
                #[cfg(feature = "text-extra")]
                tx2: None, // text-extra:
            };
            let mut block = TextBlock::new(vec![Run { text: s.text.clone(), style: rs }], crate::style::TextAlign::Left, WrapMode::None, None, false, s.p.fs.max(1.0), s.p.fs.max(1.0) * 1.2);
            let (w, _) = block.layout(self.eng, None);
            let baseline = block.lines().first().map(|l| l.baseline).unwrap_or(0.0);
            laid.push(Laid { block, p: s.p.clone(), x: px, y: py, w, baseline });
            px += w;
        }
        finish_chunk(&mut laid, chunk_start, chunk_x0, anchor);
        let _ = n;
        for l in laid.iter_mut() {
            let bb = Rect::from_xywh(l.x, l.y - l.p.fs, l.w.max(1.0), l.p.fs * 1.2).unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap());
            let fill = if matches!(l.p.fill, PaintSrc::None) { None } else { self.make_fill(&l.p.fill, l.p.fill_op, &l.p, bb, ts) };
            let stroke_on = !matches!(l.p.stroke, PaintSrc::None) && l.p.sw > 0.0;
            let lines = l.block.lines();
            for line in &lines {
                for g in line.glyphs {
                    let Some(gp) = self.eng.glyph_path(g) else { continue };
                    let gx = l.x + g.x - line.x_shift + g.font_size * g.x_offset;
                    let gy = l.y + (line.baseline - l.baseline) + g.y - g.font_size * g.y_offset;
                    let Some(path) = gp.as_ref().clone().transform(Transform::from_translate(gx, gy)) else { continue };
                    if let Some(f) = &fill {
                        target.fill_path(&path, &paint_of(f), FillRule::Winding, ts, clip);
                    }
                    if stroke_on {
                        self.stroke_path(&path, target, ts, clip, &l.p, bb);
                    }
                }
            }
        }
    }

    // ---- filters -----------------------------------------------------------------------------

    fn apply_filter(&mut self, fid: &str, layer: Pixmap, bb: Option<Rect>, ts: Transform, props: &Props) -> Pixmap {
        let doc = self.doc;
        let Some(&id) = doc.ids.get(fid) else { return layer };
        let fnode = &doc.nodes[id];
        if fnode.tag != "filter" {
            return layer;
        }
        let (w, h) = (layer.width(), layer.height());
        let obb = self.get(fnode, "filterunits") != Some("userSpaceOnUse");
        let b = bb.unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap());
        if obb && bb.is_none() {
            return Pixmap::new(w, h).unwrap_or(layer);
        }
        let fs = props.fs;
        let dim = |r: &Self, k: &str, axis: u8, d: f32, size: f32, origin: f32| -> f32 {
            match r.get(fnode, k) {
                Some(v) if obb => origin + (if let Some(p) = v.strip_suffix('%') { p.trim().parse::<f32>().unwrap_or(0.0) / 100.0 } else { v.parse::<f32>().unwrap_or(d) }) * size,
                Some(v) => r.len(v, axis, fs).unwrap_or(0.0),
                None if obb => origin + d * size,
                None => match axis { 0 => d * r.vp.0, _ => d * r.vp.1 },
            }
        };
        let (rx, ry) = (dim(self, "x", 0, -0.1, b.width(), b.left()), dim(self, "y", 1, -0.1, b.height(), b.top()));
        let (rw, rh) = (dim(self, "width", 0, 1.2, b.width(), 0.0), dim(self, "height", 1, 1.2, b.height(), 0.0));
        let ksx = (ts.sx * ts.sx + ts.ky * ts.ky).sqrt();
        let ksy = (ts.kx * ts.kx + ts.sy * ts.sy).sqrt();
        let mut results: HashMap<String, Pixmap> = HashMap::new();
        let mut cur = layer.clone();
        let get_in = |name: Option<&str>, cur: &Pixmap, results: &HashMap<String, Pixmap>, src: &Pixmap| -> Pixmap {
            match name {
                Some("SourceGraphic") => src.clone(),
                Some("SourceAlpha") => {
                    let mut p = src.clone();
                    for px in p.data_mut().chunks_exact_mut(4) {
                        px[0] = 0;
                        px[1] = 0;
                        px[2] = 0;
                    }
                    p
                }
                Some(n) if results.contains_key(n) => results[n].clone(),
                _ => cur.clone(),
            }
        };
        for c in &fnode.children {
            let SChild::El(ci) = c else { continue };
            let pn = &doc.nodes[*ci];
            let inp = get_in(self.get(pn, "in"), &cur, &results, &layer);
            let num = |k: &str, d: f32| self.get(pn, k).and_then(|v| v.split(|c: char| c == ',' || c.is_whitespace()).next().and_then(|x| x.parse::<f32>().ok())).unwrap_or(d);
            let out: Option<Pixmap> = match pn.tag.as_str() {
                "fegaussianblur" => {
                    let sd: Vec<f32> = self.get(pn, "stddeviation").map(parse_numbers).unwrap_or_default();
                    let (sx, sy) = match sd.len() {
                        1 => (sd[0], sd[0]),
                        2 => (sd[0], sd[1]),
                        _ => (0.0, 0.0),
                    };
                    let mut p = inp;
                    blur(&mut p, sx * ksx, sy * ksy);
                    Some(p)
                }
                "feoffset" => Some(shift(&inp, num("dx", 0.0) * ksx, num("dy", 0.0) * ksy)),
                "fedropshadow" => {
                    let sd: Vec<f32> = self.get(pn, "stddeviation").map(parse_numbers).unwrap_or_else(|| vec![2.0]);
                    let (sx, sy) = match sd.len() {
                        1 => (sd[0], sd[0]),
                        2 => (sd[0], sd[1]),
                        _ => (2.0, 2.0),
                    };
                    let col = self.get(pn, "flood-color").and_then(|v| css::parse_color(v, props.color)).unwrap_or(Rgba::BLACK);
                    let fo = Self::opacity(self.get(pn, "flood-opacity")).unwrap_or(1.0);
                    let mut sh = tint_alpha(&inp, col.with_alpha_mul(fo));
                    blur(&mut sh, sx * ksx, sy * ksy);
                    let mut sh = shift(&sh, num("dx", 2.0) * ksx, num("dy", 2.0) * ksy);
                    sh.draw_pixmap(0, 0, inp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                    Some(sh)
                }
                "feflood" => {
                    let col = self.get(pn, "flood-color").and_then(|v| css::parse_color(v, props.color)).unwrap_or(Rgba::BLACK);
                    let fo = Self::opacity(self.get(pn, "flood-opacity")).unwrap_or(1.0);
                    let mut p = Pixmap::new(w, h);
                    if let Some(p) = p.as_mut() {
                        p.fill(col.with_alpha_mul(fo).to_skia());
                    }
                    p
                }
                "femerge" => {
                    let mut p = Pixmap::new(w, h);
                    if let Some(pm) = p.as_mut() {
                        for mc in &pn.children {
                            if let SChild::El(mi) = mc {
                                let mn = &doc.nodes[*mi];
                                let img = get_in(self.get(mn, "in"), &cur, &results, &layer);
                                pm.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                            }
                        }
                    }
                    p
                }
                "feblend" | "fecomposite" => {
                    let in2 = get_in(self.get(pn, "in2"), &cur, &results, &layer);
                    let mode = if pn.tag == "feblend" {
                        match self.get(pn, "mode") {
                            Some("multiply") => BlendMode::Multiply,
                            Some("screen") => BlendMode::Screen,
                            Some("darken") => BlendMode::Darken,
                            Some("lighten") => BlendMode::Lighten,
                            _ => BlendMode::SourceOver,
                        }
                    } else {
                        match self.get(pn, "operator") {
                            Some("in") => BlendMode::SourceIn,
                            Some("out") => BlendMode::SourceOut,
                            Some("atop") => BlendMode::SourceAtop,
                            Some("xor") => BlendMode::Xor,
                            _ => BlendMode::SourceOver,
                        }
                    };
                    let mut p = in2;
                    p.draw_pixmap(0, 0, inp.as_ref(), &PixmapPaint { blend_mode: mode, ..PixmapPaint::default() }, Transform::identity(), None);
                    Some(p)
                }
                "fecolormatrix" => {
                    let vals: Vec<f32> = self.get(pn, "values").map(parse_numbers).unwrap_or_default();
                    let m = color_matrix(self.get(pn, "type").unwrap_or("matrix"), &vals);
                    let mut p = inp;
                    apply_matrix(&mut p, &m, self.get(pn, "color-interpolation-filters") != Some("sRGB"));
                    Some(p)
                }
                _ => None,
            };
            if let Some(o) = out {
                if let Some(name) = self.get(pn, "result") {
                    results.insert(name.to_string(), o.clone());
                }
                cur = o;
            }
        }
        // Clip to the filter region.
        let Some(rp) = rect_path(rx, ry, rw, rh) else { return cur };
        let Some(rm) = clip_with_path(None, &rp, ts, w, h) else { return cur };
        let Some(mut out) = Pixmap::new(w, h) else { return cur };
        out.draw_pixmap(0, 0, cur.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&rm));
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Filter helpers (premultiplied RGBA8)
// ---------------------------------------------------------------------------------------------

fn tint_alpha(src: &Pixmap, c: Rgba) -> Pixmap {
    let mut out = Pixmap::new(src.width(), src.height()).unwrap();
    let (r, g, b) = (c.r * c.a, c.g * c.a, c.b * c.a);
    for (d, s) in out.data_mut().chunks_exact_mut(4).zip(src.data().chunks_exact(4)) {
        let a = s[3] as f32 / 255.0;
        d[0] = (r * a * 255.0 + 0.5) as u8;
        d[1] = (g * a * 255.0 + 0.5) as u8;
        d[2] = (b * a * 255.0 + 0.5) as u8;
        d[3] = (c.a * a * 255.0 + 0.5) as u8;
    }
    out
}

fn shift(src: &Pixmap, dx: f32, dy: f32) -> Pixmap {
    let mut out = Pixmap::new(src.width(), src.height()).unwrap();
    let frac = dx.fract() != 0.0 || dy.fract() != 0.0;
    out.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &PixmapPaint { quality: if frac { FilterQuality::Bilinear } else { FilterQuality::Nearest }, ..PixmapPaint::default() },
        Transform::from_translate(dx, dy),
        None,
    );
    out
}

/// Box-blur windows approximating a gaussian (three passes).
fn box_sizes(sigma: f32) -> [(usize, usize); 3] {
    let d = (sigma * 3.0 * (2.0 * std::f32::consts::PI).sqrt() / 4.0 + 0.5).floor().max(1.0) as usize;
    if d % 2 == 1 {
        [(d / 2, d / 2); 3]
    } else {
        [(d / 2, d / 2 - 1), (d / 2 - 1, d / 2), (d / 2, d / 2)]
    }
}

fn box_pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, l: usize, r: usize, horizontal: bool) {
    let (len, lines, stride_i, stride_l) = if horizontal { (w, h, 4, w * 4) } else { (h, w, w * 4, 4) };
    let win = (l + r + 1) as u32;
    for line in 0..lines {
        let base = line * stride_l;
        let mut sum = [0u32; 4];
        // initial window for position 0: [-l, r]
        for i in 0..=r.min(len - 1) {
            for c in 0..4 {
                sum[c] += src[base + i * stride_i + c] as u32;
            }
        }
        for i in 0..len {
            for c in 0..4 {
                dst[base + i * stride_i + c] = ((sum[c] + win / 2) / win) as u8;
            }
            let add = i + r + 1;
            if add < len {
                for c in 0..4 {
                    sum[c] += src[base + add * stride_i + c] as u32;
                }
            }
            if i >= l {
                let rem = i - l;
                for c in 0..4 {
                    sum[c] -= src[base + rem * stride_i + c] as u32;
                }
            }
        }
    }
}

fn blur(pm: &mut Pixmap, sx: f32, sy: f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let mut tmp = vec![0u8; w * h * 4];
    for (sigma, horizontal) in [(sx, true), (sy, false)] {
        if sigma < 0.3 {
            continue;
        }
        for (l, r) in box_sizes(sigma) {
            box_pass(pm.data(), &mut tmp, w, h, l, r, horizontal);
            pm.data_mut().copy_from_slice(&tmp);
        }
    }
}

fn color_matrix(kind: &str, v: &[f32]) -> [f32; 20] {
    let id = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    match kind {
        "saturate" => {
            let s = v.first().copied().unwrap_or(1.0);
            [
                0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ]
        }
        "huerotate" => {
            let a = v.first().copied().unwrap_or(0.0).to_radians();
            let (s, c) = a.sin_cos();
            [
                0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.0, 0.0,
                0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0.0, 0.0,
                0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ]
        }
        "luminancetoalpha" => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2125, 0.7154, 0.0721, 0.0, 0.0],
        _ => {
            if v.len() == 20 {
                let mut m = [0.0; 20];
                m.copy_from_slice(v);
                m
            } else {
                id
            }
        }
    }
}

fn s2l(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn l2s(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn apply_matrix(pm: &mut Pixmap, m: &[f32; 20], linear: bool) {
    for px in pm.data_mut().chunks_exact_mut(4) {
        let a = px[3] as f32 / 255.0;
        if a <= 0.0 && m[19] == 0.0 && m[15] == 0.0 && m[16] == 0.0 && m[17] == 0.0 && m[18] == 0.0 {
            continue;
        }
        let un = |v: u8| if a > 0.0 { (v as f32 / 255.0 / a).min(1.0) } else { 0.0 };
        let (mut r, mut g, mut b) = (un(px[0]), un(px[1]), un(px[2]));
        if linear {
            (r, g, b) = (s2l(r), s2l(g), s2l(b));
        }
        let o = |i: usize| (m[i] * r + m[i + 1] * g + m[i + 2] * b + m[i + 3] * a + m[i + 4]).clamp(0.0, 1.0);
        let (mut nr, mut ng, mut nb, na) = (o(0), o(5), o(10), o(15));
        if linear {
            (nr, ng, nb) = (l2s(nr), l2s(ng), l2s(nb));
        }
        px[0] = (nr * na * 255.0 + 0.5) as u8;
        px[1] = (ng * na * 255.0 + 0.5) as u8;
        px[2] = (nb * na * 255.0 + 0.5) as u8;
        px[3] = (na * 255.0 + 0.5) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_viewbox() {
        assert_eq!(abs_len("12px", 16.0), Some(12.0));
        assert_eq!(abs_len("2em", 10.0), Some(20.0));
        assert_eq!(abs_len("1e1", 10.0), Some(10.0));
        assert_eq!(abs_len("1in", 10.0), Some(96.0));
        let doc = SvgDoc::from_str("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 50' width='200'><rect width='10' height='10'/></svg>").unwrap();
        assert_eq!(doc.intrinsic(), (Some(200.0), Some(100.0), Some(2.0)));
    }

    #[test]
    fn renders_rect() {
        let doc = SvgDoc::from_str("<svg viewBox='0 0 10 10'><rect width='10' height='10' fill='#f00'/></svg>").unwrap();
        let mut pm = Pixmap::new(20, 20).unwrap();
        crate::text::with_engine(&[], |eng| paint_doc(&doc, eng, &Base::standalone(), &mut pm, Transform::identity(), None, (0.0, 0.0, 20.0, 20.0)));
        let p = pm.pixel(10, 10).unwrap();
        assert_eq!((p.red(), p.green(), p.blue(), p.alpha()), (255, 0, 0, 255));
    }
}
