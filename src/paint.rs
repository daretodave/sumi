//! Rasterizes a laid-out box tree with tiny-skia.

use crate::css::{Len, LenCtx, Rgba};
use crate::gradient;
use crate::img::{self, Decoded};
use crate::layout::{BoxKind, LayoutTree};
use crate::shadow::{Shadow, blur_tint};
use crate::style::*;
use crate::text::{TextBlock, TextEngine};
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    FillRule, FilterQuality, LineCap, Mask, Paint, Path, PathBuilder, Pattern, Pixmap, PixmapPaint, Rect, SpreadMode, Stroke,
    StrokeDash, Transform,
};

#[path = "fx_paint.rs"]
mod fx_paint; // fx:

const KAPPA: f32 = 0.552_284_75;

pub(crate) type Radii = [(f32, f32); 4];

pub struct Painter<'a> {
    pub(crate) tree: &'a mut LayoutTree,
    pub(crate) eng: &'a mut TextEngine,
    pub(crate) cw: u32,
    pub(crate) ch: u32,
    pub(crate) scale: f32,
    images: HashMap<String, Option<Rc<Decoded>>>,
    pub(crate) x3: crate::transform3d::State, // transform3d: perspective / preserve-3d state
}

/// Renders the tree to a pixmap of `ceil(size * scale)` pixels.
pub fn render(tree: &mut LayoutTree, eng: &mut TextEngine, scale: f32) -> Option<Pixmap> {
    let cw = (tree.width * scale).ceil().max(1.0) as u32;
    let ch = (tree.height * scale).ceil().max(1.0) as u32;
    let mut pm = Pixmap::new(cw, ch)?;
    let root = tree.root;
    if tree.lines {
        crate::layout::standards::snap(&mut tree.boxes, root, (0.0, 0.0), (0.0, 0.0), false, scale);
        crate::layout::standards::lift(&mut tree.boxes, root);
    }
    let mut p = Painter { tree, eng, cw, ch, scale, images: HashMap::new(), x3: Default::default() };
    p.paint_box(root, &mut pm, Transform::from_scale(scale, scale), None, true);
    Some(pm)
}

// ---------------------------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------------------------

pub(crate) fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)).map(PathBuilder::from_rect)
}

pub(crate) fn rrect_path(x: f32, y: f32, w: f32, h: f32, r: &Radii) -> Option<Path> {
    if r.iter().all(|&(a, b)| a <= 0.0 || b <= 0.0) {
        return rect_path(x, y, w, h);
    }
    let [tl, tr, br, bl] = *r;
    let k = KAPPA;
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl.0, y);
    pb.line_to(x + w - tr.0, y);
    pb.cubic_to(x + w - tr.0 + k * tr.0, y, x + w, y + tr.1 - k * tr.1, x + w, y + tr.1);
    pb.line_to(x + w, y + h - br.1);
    pb.cubic_to(x + w, y + h - br.1 + k * br.1, x + w - br.0 + k * br.0, y + h, x + w - br.0, y + h);
    pb.line_to(x + bl.0, y + h);
    pb.cubic_to(x + bl.0 - k * bl.0, y + h, x, y + h - bl.1 + k * bl.1, x, y + h - bl.1);
    pb.line_to(x, y + tl.1);
    pb.cubic_to(x, y + tl.1 - k * tl.1, x + tl.0 - k * tl.0, y, x + tl.0, y);
    pb.close();
    pb.finish()
}

pub(crate) fn resolve_radii(s: &Style, w: f32, h: f32) -> Radii {
    let mut r = [(0.0f32, 0.0f32); 4];
    for i in 0..4 {
        let (a, b) = s.radius[i];
        r[i] = (a.resolve(w).unwrap_or(0.0).max(0.0), b.resolve(h).unwrap_or(0.0).max(0.0));
    }
    let mut f = 1.0f32;
    let mut chk = |sum: f32, avail: f32| {
        if sum > avail && sum > 0.0 {
            f = f.min(avail / sum);
        }
    };
    chk(r[0].0 + r[1].0, w);
    chk(r[3].0 + r[2].0, w);
    chk(r[0].1 + r[3].1, h);
    chk(r[1].1 + r[2].1, h);
    if f < 1.0 {
        for c in r.iter_mut() {
            c.0 *= f;
            c.1 *= f;
        }
    }
    r
}

pub(crate) fn shrink_radii(r: &Radii, top: f32, right: f32, bottom: f32, left: f32) -> Radii {
    [
        ((r[0].0 - left).max(0.0), (r[0].1 - top).max(0.0)),
        ((r[1].0 - right).max(0.0), (r[1].1 - top).max(0.0)),
        ((r[2].0 - right).max(0.0), (r[2].1 - bottom).max(0.0)),
        ((r[3].0 - left).max(0.0), (r[3].1 - bottom).max(0.0)),
    ]
}

pub(crate) fn has_radius(r: &Radii) -> bool {
    r.iter().any(|&(a, b)| a > 0.0 && b > 0.0)
}

pub(crate) fn mask_from_path(base: Option<&Mask>, path: &Path, ts: Transform, w: u32, h: u32) -> Option<Mask> {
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

pub(crate) fn solid(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.to_skia());
    p.anti_alias = true;
    p
}

/// Device-space integer bounds of a local rect, grown by `margin`. When `clamp` is set the result is
/// limited to the canvas; blurred layers pass `false` so the blur sees the full shape.
#[allow(clippy::too_many_arguments)]
fn device_bounds(ts: Transform, x: f32, y: f32, w: f32, h: f32, cw: u32, ch: u32, margin: f32, clamp: bool) -> Option<(i32, i32, u32, u32)> {
    let mut pts = [
        tiny_skia::Point::from_xy(x, y),
        tiny_skia::Point::from_xy(x + w, y),
        tiny_skia::Point::from_xy(x, y + h),
        tiny_skia::Point::from_xy(x + w, y + h),
    ];
    ts.map_points(&mut pts);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return None;
    }
    let mut x0 = (x0 - margin).floor() as i32;
    let mut y0 = (y0 - margin).floor() as i32;
    let mut x1 = (x1 + margin).ceil() as i32;
    let mut y1 = (y1 + margin).ceil() as i32;
    if clamp {
        x0 = x0.max(0);
        y0 = y0.max(0);
        x1 = x1.min(cw as i32);
        y1 = y1.min(ch as i32);
    }
    let (dw, dh) = (x1 as i64 - x0 as i64, y1 as i64 - y0 as i64);
    if dw <= 0 || dh <= 0 || dw.saturating_mul(dh) > 48_000_000 {
        return None;
    }
    Some((x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

fn mask_mul(a: &mut Mask, b: &Mask) {
    for (x, y) in a.data_mut().iter_mut().zip(b.data().iter()) {
        *x = ((*x as u32 * *y as u32 + 127) / 255) as u8;
    }
}

// ---------------------------------------------------------------------------------------------
// Painter
// ---------------------------------------------------------------------------------------------

impl Painter<'_> {
    pub(crate) fn css_transform(&self, s: &Style, w: f32, h: f32, ts: Transform) -> Transform {
        if s.transform.is_empty() {
            return ts;
        }
        let ox = s.transform_origin.0.resolve(w).unwrap_or(w / 2.0);
        let oy = s.transform_origin.1.resolve(h).unwrap_or(h / 2.0);
        let mut t = ts.pre_translate(ox, oy);
        for f in &s.transform {
            let m = match *f {
                Tf::Translate(x, y) => Transform::from_translate(x.resolve(w).unwrap_or(0.0), y.resolve(h).unwrap_or(0.0)),
                Tf::Scale(x, y) => Transform::from_scale(x, y),
                Tf::Rotate(a) => Transform::from_rotate(a.to_degrees()),
                Tf::Skew(a, b) => Transform::from_row(1.0, b.tan(), a.tan(), 1.0, 0.0, 0.0),
                Tf::Matrix(m) => Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]),
            };
            t = t.pre_concat(m);
        }
        t.pre_translate(-ox, -oy)
    }

    /// Union of this box's subtree in its local coordinates; `None` if descendants use transforms.
    pub(crate) fn subtree_bounds(&self, idx: usize, top: bool) -> Option<[f32; 4]> {
        let b = &self.tree.boxes[idx];
        if !top && !b.style.transform.is_empty() {
            return None;
        }
        let mut x0 = 0.0f32;
        let mut y0 = 0.0f32;
        let mut x1 = b.w;
        let mut y1 = b.h;
        let mut grow = 0.0f32;
        for s in &b.style.box_shadow {
            if !s.inset {
                grow = grow.max(s.x.abs().max(s.y.abs()) + s.blur * 1.5 + s.spread.max(0.0));
            }
        }
        if matches!(b.kind, BoxKind::Text(_)) {
            grow = grow.max(b.style.font_size * 1.5);
            for s in b.style.text_shadow.iter() {
                grow = grow.max(s.x.abs().max(s.y.abs()) + s.blur * 1.5);
            }
        }
        let grow = grow.max(0.0) + Self::fx_grow(&b.style) * 1.0; // fx: filter chains paint outside the box
        x0 -= grow;
        y0 -= grow;
        x1 += grow;
        y1 += grow;
        for &c in &b.children {
            let cb = self.subtree_bounds(c, false)?;
            let child = &self.tree.boxes[c];
            x0 = x0.min(child.x + cb[0]);
            y0 = y0.min(child.y + cb[1]);
            x1 = x1.max(child.x + cb[2]);
            y1 = y1.max(child.y + cb[3]);
        }
        Some([x0, y0, x1, y1])
    }

    pub(crate) fn paint_box(&mut self, idx: usize, target: &mut Pixmap, parent_ts: Transform, clip: Option<&Mask>, is_root: bool) {
        let (style, bx, by, bw, bh) = {
            let b = &self.tree.boxes[idx];
            (b.style.clone(), b.x, b.y, b.w, b.h)
        };
        let base = if is_root { parent_ts } else { parent_ts.pre_translate(bx, by) };
        // transform3d: elements with 3D / individual transforms or inside a preserve-3d context take a separate path.
        let needs3 = self.x3.ctx.is_some() || style.ext.as_ref().is_some_and(|e| e.t3.active());
        let ts = if needs3 {
            match self.paint_box_3d(idx, target, parent_ts, clip, is_root) {
                crate::transform3d::Outcome::Affine(t) => t,
                crate::transform3d::Outcome::Done => return,
            }
        } else {
            self.css_transform(&style, bw, bh, base)
        };
        if !ts.is_finite() {
            return;
        }
        if style.fx.is_some() && self.paint_fx(idx, &style, ts, target, clip) {
            return; // fx:
        }
        if style.opacity < 1.0 || style.mix_blend != tiny_skia::BlendMode::SourceOver || style.isolate {
            // bgclip: mix-blend-mode / isolation also render the subtree as a group
            if style.opacity <= 0.0 {
                return;
            }
            // Render into an offscreen layer covering the subtree, then composite with opacity.
            let region = match self.subtree_bounds(idx, true) {
                Some(bb) => device_bounds(ts, bb[0], bb[1], bb[2] - bb[0], bb[3] - bb[1], self.cw, self.ch, 2.0, true),
                None => Some((0, 0, self.cw, self.ch)),
            };
            let Some((rx, ry, rw, rh)) = region else { return };
            let Some(mut layer) = Pixmap::new(rw, rh) else { return };
            let lts = ts.post_translate(-(rx as f32), -(ry as f32));
            self.paint_content(idx, &mut layer, lts, None, Some((rx, ry)));
            let pp = PixmapPaint { opacity: style.opacity, blend_mode: style.mix_blend, ..PixmapPaint::default() };
            target.draw_pixmap(rx, ry, layer.as_ref(), &pp, Transform::identity(), clip);
        } else {
            self.paint_content(idx, target, ts, clip, None);
        }
    }

    /// `layer_origin` is Some when `target` is an offscreen layer whose top-left sits at that device offset.
    pub(crate) fn paint_content(&mut self, idx: usize, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, layer_origin: Option<(i32, i32)>) {
        let (style, w, h, border, padding, children) = {
            let b = &self.tree.boxes[idx];
            (b.style.clone(), b.w, b.h, b.border, b.padding, b.children.clone())
        };
        let _ = padding;
        let cur_full = self.x3.cur_full.take(); // transform3d
        let radii = resolve_radii(&style, w, h);
        let (tw, th) = (target.width(), target.height());

        // Mask for rounded boxes (border box).
        let rounded_mask: Option<Mask> = if has_radius(&radii) {
            rrect_path(0.0, 0.0, w, h, &radii).and_then(|p| mask_from_path(clip, &p, ts, tw, th))
        } else {
            None
        };
        let box_clip: Option<&Mask> = rounded_mask.as_ref().or(clip);

        // borders: negative z-index children of a non-stacking-context box paint behind its own background.
        let early_neg = !style.overflow_hidden
            && idx != self.tree.root
            && style.z_index.is_none()
            && !crate::borders::forms_stacking_context(&style)
            && children.iter().any(|&c| self.tree.boxes[c].style.z_index.is_some_and(|z| z < 0));
        if early_neg {
            let mut neg: Vec<usize> = children.iter().copied().filter(|&c| self.tree.boxes[c].style.z_index.is_some_and(|z| z < 0)).collect();
            neg.sort_by_key(|&c| self.tree.boxes[c].style.z_index);
            for c in neg {
                self.paint_box(c, target, ts, clip, false);
            }
        }
        #[cfg(feature = "forms")]
        let framed = style.visible && self.paint_fieldset(idx, w, h, target, ts, clip, layer_origin); // forms:
        #[cfg(not(feature = "forms"))]
        let framed = false;
        if style.visible && w > 0.0 && h > 0.0 && !framed {
            self.paint_outer_shadows(&style, w, h, &radii, target, ts, clip, layer_origin);
            if crate::bgclip::wants_ext(&style) {
                self.paint_background_ext(idx, &style, w, h, border, padding, &radii, target, ts, box_clip); // bgclip:
            } else {
                self.paint_background(&style, w, h, border, &radii, target, ts, box_clip, layer_origin);
            }
            #[cfg(feature = "forms")]
            if let Some(n) = &style.native {
                crate::forms::paint(n, w, h, target, ts, clip); // forms: native check boxes and radio buttons
            }
            self.paint_inset_shadows(&style, w, h, border, &radii, target, ts, box_clip);
            self.paint_border(&style, w, h, border, &radii, target, ts, clip);
        }

        // Content of leaves.
        if style.visible {
            let pad = self.tree.boxes[idx].padding;
            let cx = border[3] + pad[3];
            let cy = border[0] + pad[0];
            let cwid = (w - border[1] - border[3] - pad[1] - pad[3]).max(0.0);
            let chei = (h - border[0] - border[2] - pad[0] - pad[2]).max(0.0);
            let room = cwid + self.tree.boxes[idx].line_width() - w;
            let scale = self.scale;
            match &mut self.tree.boxes[idx].kind {
                BoxKind::Text(block) => {
                    // A column of 133.33px is painted 133px wide, but its text was measured with the exact width and must not
                    // wrap once more for that.
                    let tall = |b: &mut TextBlock, eng: &mut TextEngine, w: f32| b.layout(eng, Some(w)).1;
                    let wrap = if room > cwid && !block.is_empty() && tall(block, self.eng, cwid) > chei + 0.5 && tall(block, self.eng, room) <= chei + 0.5 { room } else { cwid };
                    paint_text(block, self.eng, target, ts.pre_translate(cx, cy), box_clip, wrap, scale, layer_origin);
                }
                BoxKind::Svg(doc) => {
                    // svg:
                    let doc = doc.clone();
                    crate::svg::paint_doc(&doc, self.eng, &crate::svg::Base::from_style(&style), target, ts, box_clip, (cx, cy, cwid, chei));
                }
                BoxKind::Image(Some(d)) => {
                    let d = d.clone();
                    paint_image(&d, &style, target, ts, box_clip, (cx, cy, cwid, chei), scale);
                }
                _ => {}
            }
        }

        // Children.
        if self.x3.skip_children {
            return; // transform3d: children of a preserve-3d element are painted separately
        }
        if children.is_empty() {
            self.paint_outline(&style, w, h, &radii, target, ts, clip); // borders: outline
            return;
        }
        let mut order = children.clone();
        order.sort_by_key(|&c| {
            let s = &self.tree.boxes[c].style;
            let k = (s.is_positioned() || crate::borders::forms_stacking_context(s)) as u8;
            #[cfg(feature = "float")]
            let k = if k == 1 { 3 } else if crate::float::is_floated(s) { 1 } else if crate::layout::standards::on() && self.tree.boxes[c].tag == "#ifc" { 2 } else { 0 }; // float: block bg < floats < inline content
            (s.z_index.unwrap_or(0), k)
        });
        #[cfg(feature = "css-extra")]
        let cm = crate::cssx::clip_margin(&style); // css-extra: overflow-clip-margin
        #[cfg(not(feature = "css-extra"))]
        let cm = 0.0f32;
        let child_mask: Option<Mask> = if style.overflow_hidden {
            let inner = shrink_radii(&radii, border[0], border[1], border[2], border[3]);
            rrect_path(border[3] - cm, border[0] - cm, w - border[1] - border[3] + 2.0 * cm, h - border[0] - border[2] + 2.0 * cm, &inner)
                .and_then(|p| mask_from_path(clip, &p, ts, tw, th))
        } else {
            None
        };
        let child_clip = child_mask.as_ref().or(clip);
        if let Some(full) = cur_full {
            self.paint_children_3d(idx, target, full, child_clip); // transform3d
            self.paint_outline(&style, w, h, &radii, target, ts, clip);
            return;
        }
        let persp = crate::transform3d::parent_perspective(&style, w, h); // transform3d
        for c in order {
            if early_neg && self.tree.boxes[c].style.z_index.is_some_and(|z| z < 0) {
                continue;
            }
            self.x3.ctx = None;
            self.x3.persp = persp;
            self.paint_box(c, target, ts, child_clip, false);
        }
        self.paint_outline(&style, w, h, &radii, target, ts, clip); // borders: outline
    }

    /// forms: a `<fieldset>` with a `<legend>`. Returns false for anything else.
    #[cfg(feature = "forms")]
    #[allow(clippy::too_many_arguments)]
    fn paint_fieldset(&mut self, idx: usize, w: f32, h: f32, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, layer_origin: Option<(i32, i32)>) -> bool {
        let Some(crate::forms::Legend { top, gap: [x, y, gw, gh], style: s, border }) = crate::forms::legend(self.tree, idx) else { return false };
        let (h, ts) = (h - top, ts.pre_translate(0.0, top));
        let (tw, th) = (target.width(), target.height());
        let radii = resolve_radii(&s, w, h);
        let rounded = if has_radius(&radii) { rrect_path(0.0, 0.0, w, h, &radii).and_then(|p| mask_from_path(clip, &p, ts, tw, th)) } else { None };
        let inside = rounded.as_ref().or(clip);
        self.paint_outer_shadows(&s, w, h, &radii, target, ts, clip, layer_origin);
        self.paint_background(&s, w, h, border, &radii, target, ts, inside, layer_origin);
        self.paint_inset_shadows(&s, w, h, border, &radii, target, ts, inside);
        // everything but the legend
        let mut around = PathBuilder::new();
        for (x, y, w, h) in [(-1.0, -1.0, w + 2.0, h + 2.0), (x, y, gw, gh)] {
            if let Some(r) = Rect::from_xywh(x, y, w, h) {
                around.push_rect(r);
            }
        }
        let open = around.finish().and_then(|p| {
            let mut m = clip.cloned().or_else(|| Mask::new(tw, th))?;
            match clip {
                Some(_) => m.intersect_path(&p, FillRule::EvenOdd, true, ts),
                None => m.fill_path(&p, FillRule::EvenOdd, true, ts),
            }
            Some(m)
        });
        self.paint_border(&s, w, h, border, &radii, target, ts, open.as_ref().or(clip));
        true
    }

    // ---- shadows -----------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn paint_outer_shadows(&mut self, s: &Style, w: f32, h: f32, radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, _lo: Option<(i32, i32)>) {
        let outers: Vec<&Shadow> = s.box_shadow.iter().filter(|sh| !sh.inset && sh.color.a > 0.0).collect();
        if outers.is_empty() {
            return;
        }
        let (tw, th) = (target.width(), target.height());
        // Exclusion mask: everything outside the border box.
        let Some(box_path) = rrect_path(0.0, 0.0, w, h, radii) else { return };
        let Some(mut excl) = Mask::new(tw, th) else { return };
        excl.fill_path(&box_path, FillRule::Winding, true, ts);
        excl.invert();
        if let Some(c) = clip {
            mask_mul(&mut excl, c);
        }
        for sh in outers.into_iter().rev() {
            let sp = sh.spread;
            let sr: Radii = std::array::from_fn(|i| ((radii[i].0 + sp).max(0.0), (radii[i].1 + sp).max(0.0)));
            let (sx, sy, sw, shh) = (sh.x - sp, sh.y - sp, w + 2.0 * sp, h + 2.0 * sp);
            if sw <= 0.0 || shh <= 0.0 {
                continue;
            }
            let Some(path) = rrect_path(sx, sy, sw, shh, &sr) else { continue };
            if sh.blur <= 0.0 {
                target.fill_path(&path, &solid(sh.color), FillRule::Winding, ts, Some(&excl));
                continue;
            }
            let sigma = sh.blur / 2.0 * self.scale;
            let margin = (sigma * 3.0).ceil();
            let Some((rx, ry, rw, rh)) = device_bounds(ts, sx, sy, sw, shh, tw, th, margin, false) else { continue };
            let Some(mut layer) = Pixmap::new(rw, rh) else { continue };
            let lts = ts.post_translate(-(rx as f32), -(ry as f32));
            layer.fill_path(&path, &solid(Rgba::BLACK), FillRule::Winding, lts, None);
            let blurred = blur_tint(&layer, sigma, sh.color);
            target.draw_pixmap(rx, ry, blurred.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&excl));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_inset_shadows(&mut self, s: &Style, w: f32, h: f32, border: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        let insets: Vec<&Shadow> = s.box_shadow.iter().filter(|sh| sh.inset && sh.color.a > 0.0).collect();
        if insets.is_empty() {
            return;
        }
        let (tw, th) = (target.width(), target.height());
        let inner = shrink_radii(radii, border[0], border[1], border[2], border[3]);
        let (px, py, pw, ph) = (border[3], border[0], w - border[1] - border[3], h - border[0] - border[2]);
        let Some(pad_path) = rrect_path(px, py, pw, ph, &inner) else { return };
        let Some(pad_mask) = mask_from_path(clip, &pad_path, ts, tw, th) else { return };
        for sh in insets.into_iter().rev() {
            let sigma = sh.blur / 2.0 * self.scale;
            let margin = (sigma * 3.0).ceil() + 2.0;
            let Some((rx, ry, rw, rh)) = device_bounds(ts, px, py, pw, ph, tw, th, margin, false) else { continue };
            let Some(mut layer) = Pixmap::new(rw, rh) else { continue };
            let lts = ts.post_translate(-(rx as f32), -(ry as f32));
            // Frame: a huge rect minus the (offset, shrunk) hole.
            let sp = sh.spread;
            let hole_r: Radii = std::array::from_fn(|i| ((inner[i].0 - sp).max(0.0), (inner[i].1 - sp).max(0.0)));
            let big = 100000.0;
            let mut pb = PathBuilder::new();
            pb.push_rect(Rect::from_xywh(-big, -big, 2.0 * big + w, 2.0 * big + h).unwrap());
            let Some(hole) = rrect_path(px + sh.x + sp, py + sh.y + sp, pw - 2.0 * sp, ph - 2.0 * sp, &hole_r) else { continue };
            let Some(frame_outer) = pb.finish() else { continue };
            let mut fb = PathBuilder::new();
            fb.push_path(&frame_outer);
            fb.push_path(&hole);
            let Some(frame) = fb.finish() else { continue };
            layer.fill_path(&frame, &solid(Rgba::BLACK), FillRule::EvenOdd, lts, None);
            let blurred = blur_tint(&layer, sigma, sh.color);
            target.draw_pixmap(rx, ry, blurred.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&pad_mask));
        }
    }

    // ---- background --------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn paint_background(&mut self, s: &Style, w: f32, h: f32, border: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, _lo: Option<(i32, i32)>) {
        let Some(border_path) = rrect_path(0.0, 0.0, w, h, radii) else { return };
        if s.background_color.a > 0.0 {
            target.fill_path(&border_path, &solid(s.background_color), FillRule::Winding, ts, clip);
        }
        let lctx = LenCtx { font_size: s.font_size, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
        // Positioning area: padding box.
        let (ax, ay, aw, ah) = (border[3], border[0], (w - border[1] - border[3]).max(0.0), (h - border[0] - border[2]).max(0.0));
        for (i, image) in s.bg_images.iter().enumerate().rev() {
            let size = *s.bg_sizes.get(i % s.bg_sizes.len().max(1)).unwrap_or(&BgSize::Auto);
            let pos = *s.bg_positions.get(i % s.bg_positions.len().max(1)).unwrap_or(&(Len::Pct(0.0), Len::Pct(0.0)));
            let rep = *s.bg_repeats.get(i % s.bg_repeats.len().max(1)).unwrap_or(&(true, true));
            match image {
                BgImage::Gradient(g) => {
                    let (tw_, th_) = match size {
                        BgSize::Explicit(a, b) => (a.resolve(aw).unwrap_or(aw), b.resolve(ah).unwrap_or(ah)),
                        _ => (aw, ah),
                    };
                    if tw_ <= 0.0 || th_ <= 0.0 {
                        continue;
                    }
                    let tiles = tile_origins(ax, ay, aw, ah, tw_, th_, pos, rep, w, h);
                    let Some(shader) = gradient::build_shader(g, tw_, th_, &lctx) else { continue };
                    for (tx, ty) in tiles {
                        let mut sh = shader.clone();
                        sh.transform(Transform::from_translate(tx, ty)); // `fill_path` applies `ts` to the shader itself
                        let paint = Paint { shader: sh, anti_alias: true, ..Paint::default() };
                        // tile rect clipped to the border box
                        let (x0, y0) = (tx.max(0.0), ty.max(0.0));
                        let (x1, y1) = ((tx + tw_).min(w), (ty + th_).min(h));
                        if let Some(p) = rect_path(x0, y0, x1 - x0, y1 - y0) {
                            target.fill_path(&p, &paint, FillRule::Winding, ts, clip);
                        }
                    }
                }
                BgImage::Url(url) => {
                    let svg_doc = crate::svg::load_data_uri(url); // svg: vector background
                    let decoded = if svg_doc.is_some() { None } else { self.load_image(url) };
                    let (iw, ih) = match (&svg_doc, &decoded) {
                        (Some(sd), _) => sd.default_size(),
                        (None, Some(d)) => (d.w as f32, d.h as f32),
                        _ => continue,
                    };
                    let (tw_, th_) = match size {
                        BgSize::Auto => (iw, ih),
                        BgSize::Cover => {
                            let k = (aw / iw).max(ah / ih);
                            (iw * k, ih * k)
                        }
                        BgSize::Contain => {
                            let k = (aw / iw).min(ah / ih);
                            (iw * k, ih * k)
                        }
                        BgSize::Explicit(a, b) => match (a.resolve(aw), b.resolve(ah)) {
                            (Some(x), Some(y)) => (x, y),
                            (Some(x), None) => (x, x * ih / iw),
                            (None, Some(y)) => (y * iw / ih, y),
                            (None, None) => (iw, ih),
                        },
                    };
                    if tw_ <= 0.0 || th_ <= 0.0 {
                        continue;
                    }
                    let dev = (tw_ * self.scale).ceil().max(1.0) as u32;
                    let dev_h = (th_ * self.scale).ceil().max(1.0) as u32;
                    let pm = match (&svg_doc, &decoded) {
                        (Some(sd), _) => crate::svg::rasterize(sd, self.eng, dev, dev_h),
                        (None, Some(d)) => d.to_pixmap(Some((dev, dev_h))),
                        _ => None,
                    };
                    let Some(pm) = pm else { continue };
                    let (pw, ph) = (pm.width() as f32, pm.height() as f32);
                    let tiles = tile_origins(ax, ay, aw, ah, tw_, th_, pos, rep, w, h);
                    for (tx, ty) in tiles {
                        // `fill_path` below applies `ts` to the shader itself, so the pattern transform must be local (adding `ts` here applied it twice and
                        // shifted images drawn inside translated layers: clipped, rotated or overflow:hidden boxes).
                        let t = Transform::from_translate(tx, ty).pre_scale(tw_ / pw, th_ / ph);
                        let paint = Paint {
                            shader: Pattern::new(pm.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, t),
                            anti_alias: true,
                            ..Paint::default()
                        };
                        let (x0, y0) = (tx.max(0.0), ty.max(0.0));
                        let (x1, y1) = ((tx + tw_).min(w), (ty + th_).min(h));
                        if let Some(p) = rect_path(x0, y0, x1 - x0, y1 - y0) {
                            target.fill_path(&p, &paint, FillRule::Winding, ts, clip);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn load_image(&mut self, src: &str) -> Option<Rc<Decoded>> {
        if let Some(c) = self.images.get(src) {
            return c.clone();
        }
        let d = img::decode_data_uri(src).map(Rc::new);
        self.images.insert(src.to_string(), d.clone());
        d
    }

    // ---- border ------------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn paint_border(&mut self, s: &Style, w: f32, h: f32, bw: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        if self.paint_border_ext(s, w, h, bw, radii, target, ts, clip) {
            return; // borders: double/groove/ridge/inset/outset, mixed dashed, border-image
        }
        let active = |i: usize| bw[i] > 0.0 && s.border_style[i] != BorderStyle::None && s.border_color[i].a > 0.0;
        if !(0..4).any(active) {
            return;
        }
        let (tw, th) = (target.width(), target.height());
        let uniform = (1..4).all(|i| bw[i] == bw[0] && s.border_color[i] == s.border_color[0] && s.border_style[i] == s.border_style[0]);
        let rounded = has_radius(radii);

        if uniform && s.border_style[0] != BorderStyle::Solid {
            // Dashed / dotted: stroke along the middle of the border.
            let b = bw[0];
            let mid = shrink_radii(radii, b / 2.0, b / 2.0, b / 2.0, b / 2.0);
            let Some(path) = rrect_path(b / 2.0, b / 2.0, w - b, h - b, &mid) else { return };
            let mut stroke = Stroke { width: b, ..Stroke::default() };
            if s.border_style[0] == BorderStyle::Dotted {
                stroke.line_cap = LineCap::Round;
                stroke.dash = StrokeDash::new(vec![0.01, b * 2.0], 0.0);
            } else {
                stroke.dash = StrokeDash::new(vec![b * 3.0, b * 3.0], 0.0);
            }
            target.stroke_path(&path, &solid(s.border_color[0]), &stroke, ts, clip);
            return;
        }

        let inner_r = shrink_radii(radii, bw[0], bw[1], bw[2], bw[3]);
        let (ix, iy, iw, ih) = (bw[3], bw[0], w - bw[1] - bw[3], h - bw[0] - bw[2]);

        if uniform {
            let Some(outer) = rrect_path(0.0, 0.0, w, h, radii) else { return };
            let mut pb = PathBuilder::new();
            pb.push_path(&outer);
            if iw > 0.0 && ih > 0.0 {
                if let Some(inner) = rrect_path(ix, iy, iw, ih, &inner_r) {
                    pb.push_path(&inner);
                }
            }
            if let Some(ring) = pb.finish() {
                target.fill_path(&ring, &solid(s.border_color[0]), FillRule::EvenOdd, ts, clip);
            }
            return;
        }

        // Per-side regions. Square corners: the trapezoid between the outer and the inner edge. Rounded corners: the border
        // curves inward past that band, so each side owns the whole wedge between its two corner mitre lines, extended
        // until they meet in the middle (otherwise a ring with one differently coloured side gets a square hole).
        let reach = if has_radius(radii) {
            let kx = if bw[1] + bw[3] > 0.0 { w / (bw[1] + bw[3]) } else { f32::MAX };
            let ky = if bw[0] + bw[2] > 0.0 { h / (bw[0] + bw[2]) } else { f32::MAX };
            kx.min(ky).max(1.0)
        } else {
            1.0
        };
        let (il, it, ir, ib) = (bw[3] * reach, bw[0] * reach, w - bw[1] * reach, h - bw[2] * reach);
        let sides: [[(f32, f32); 4]; 4] = [
            [(0.0, 0.0), (w, 0.0), (ir, it), (il, it)],
            [(w, 0.0), (w, h), (ir, ib), (ir, it)],
            [(0.0, h), (w, h), (ir, ib), (il, ib)],
            [(0.0, 0.0), (0.0, h), (il, ib), (il, it)],
        ];
        let ring = if rounded {
            let Some(outer) = rrect_path(0.0, 0.0, w, h, radii) else { return };
            let mut pb = PathBuilder::new();
            pb.push_path(&outer);
            if iw > 0.0 && ih > 0.0 {
                if let Some(inner) = rrect_path(ix, iy, iw, ih, &inner_r) {
                    pb.push_path(&inner);
                }
            }
            pb.finish()
        } else {
            None
        };
        for (i, poly) in sides.iter().enumerate() {
            if !active(i) {
                continue;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(poly[0].0, poly[0].1);
            for p in &poly[1..] {
                pb.line_to(p.0, p.1);
            }
            pb.close();
            let Some(side) = pb.finish() else { continue };
            if let Some(ring) = &ring {
                let Some(m) = mask_from_path(clip, &side, ts, tw, th) else { continue };
                target.fill_path(ring, &solid(s.border_color[i]), FillRule::EvenOdd, ts, Some(&m));
            } else {
                target.fill_path(&side, &solid(s.border_color[i]), FillRule::Winding, ts, clip);
            }
        }
    }
}

/// Top-left origins of background tiles covering the border box.
#[allow(clippy::too_many_arguments)]
fn tile_origins(ax: f32, ay: f32, aw: f32, ah: f32, tw: f32, th: f32, pos: (Len, Len), rep: (bool, bool), w: f32, h: f32) -> Vec<(f32, f32)> {
    let ox = ax + pos.0.resolve(aw - tw).unwrap_or(0.0);
    let oy = ay + pos.1.resolve(ah - th).unwrap_or(0.0);
    let axis = |o: f32, t: f32, limit: f32, repeat: bool| -> Vec<f32> {
        if !repeat {
            return vec![o];
        }
        let start = o - ((o / t).ceil()) * t; // <= 0 .. covers from left edge
        let mut v = vec![];
        let mut p = start;
        while p < limit && v.len() < 512 {
            if p + t > 0.0 {
                v.push(p);
            }
            p += t;
        }
        v
    };
    let xs = axis(ox, tw, w, rep.0);
    let ys = axis(oy, th, h, rep.1);
    let mut out = Vec::with_capacity(xs.len() * ys.len());
    for &y in &ys {
        for &x in &xs {
            if out.len() < 4096 {
                out.push((x, y));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------------------------

fn paint_image(d: &Decoded, s: &Style, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, content: (f32, f32, f32, f32), scale: f32) {
    let (cx, cy, cw, ch) = content;
    if cw <= 0.0 || ch <= 0.0 {
        return;
    }
    let (iw, ih) = (d.w as f32, d.h as f32);
    let contain = (cw / iw).min(ch / ih);
    let cover = (cw / iw).max(ch / ih);
    let (dw, dh) = match s.object_fit {
        ObjectFit::Fill => (cw, ch),
        ObjectFit::Contain => (iw * contain, ih * contain),
        ObjectFit::Cover => (iw * cover, ih * cover),
        ObjectFit::None => (iw, ih),
        ObjectFit::ScaleDown => {
            let k = contain.min(1.0);
            (iw * k, ih * k)
        }
    };
    let dx = cx + s.object_position.0.resolve(cw - dw).unwrap_or((cw - dw) / 2.0);
    let dy = cy + s.object_position.1.resolve(ch - dh).unwrap_or((ch - dh) / 2.0);
    let dev_w = (dw * scale).ceil().max(1.0) as u32;
    let dev_h = (dh * scale).ceil().max(1.0) as u32;
    let Some(pm) = d.to_pixmap(Some((dev_w, dev_h))) else { return };
    // Local transform only: `fill_path` applies `ts` to the shader (see the background-image code above).
    let t = Transform::from_translate(dx, dy).pre_scale(dw / pm.width() as f32, dh / pm.height() as f32);
    let quality = if s.ext.as_ref().is_some_and(|e| e.pixelated) { FilterQuality::Nearest } else { FilterQuality::Bilinear }; // borders: image-rendering
    let paint = Paint { shader: Pattern::new(pm.as_ref(), SpreadMode::Pad, quality, 1.0, t), anti_alias: true, ..Paint::default() };
    // Visible part: destination rect clipped to the content box.
    let (x0, y0) = (dx.max(cx), dy.max(cy));
    let (x1, y1) = ((dx + dw).min(cx + cw), (dy + dh).min(cy + ch));
    if let Some(p) = rect_path(x0, y0, x1 - x0, y1 - y0) {
        target.fill_path(&p, &paint, FillRule::Winding, ts, clip);
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_text(block: &mut TextBlock, eng: &mut TextEngine, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, width: f32, scale: f32, _lo: Option<(i32, i32)>) {
    if block.is_empty() {
        return;
    }
    let (_, total_h) = block.layout(eng, Some(width));
    let lines = block.lines();
    if lines.is_empty() {
        return;
    }
    let runs = &block.runs;

    // Inline backgrounds.
    for line in &lines {
        for (meta, x0, x1) in segments(line.glyphs, line.x_shift) {
            let Some(run) = runs.get(meta) else { continue };
            if let Some(bg) = run.style.bg {
                let sz = run.style.size;
                if let Some(p) = rect_path(x0, line.baseline - sz * 0.97, x1 - x0, sz * 1.21) {
                    target.fill_path(&p, &solid(bg), FillRule::Winding, ts, clip);
                }
            }
        }
    }

    // Text shadows (block-level: taken from the first run that has any).
    let shadows: Vec<Shadow> = runs.iter().find(|r| !r.style.shadows.is_empty()).map(|r| (*r.style.shadows).clone()).unwrap_or_default();
    for sh in shadows.iter().rev().filter(|s| s.color.a > 0.0) {
        let sigma = sh.blur / 2.0 * scale;
        let margin = (sigma * 3.0).ceil() + 2.0;
        let max_w = lines.iter().map(|l| l.width).fold(0.0f32, f32::max).max(width);
        let pad = block.base_size;
        let (tw, th) = (target.width(), target.height());
        let Some((rx, ry, rw, rh)) = device_bounds(ts, sh.x - pad, sh.y - pad, max_w + 2.0 * pad, total_h + 2.0 * pad, tw, th, margin, false) else { continue };
        let Some(mut layer) = Pixmap::new(rw, rh) else { continue };
        let lts = ts.post_translate(-(rx as f32), -(ry as f32)).pre_translate(sh.x, sh.y);
        draw_glyphs(&lines, runs, eng, &mut layer, lts, None, Some(Rgba::BLACK));
        let tinted = if sigma > 0.2 { blur_tint(&layer, sigma, sh.color) } else { blur_tint(&layer, 0.0, sh.color) };
        target.draw_pixmap(rx, ry, tinted.as_ref(), &PixmapPaint::default(), Transform::identity(), clip);
    }

    draw_glyphs(&lines, runs, eng, target, ts, clip, None);

    // Decorations.
    for line in &lines {
        for (meta, x0, x1) in segments(line.glyphs, line.x_shift) {
            let Some(run) = runs.get(meta) else { continue };
            let sz = run.style.size;
            let (uo, so, st) = eng.deco_metrics(&run.style.family, run.style.weight, run.style.italic);
            if run.style.fx.custom_deco() {
                // textfx: styled / colored / overline decorations
                let g = crate::textfx::DecoGeom { x0, x1, baseline: line.baseline, size: sz, color: run.style.color, metrics: (uo, so, st), underline: run.style.deco.underline, line_through: run.style.deco.line_through, overline: run.style.fx.overline };
                crate::textfx::paint_deco(target, ts, clip, &run.style.fx, &g);
                continue;
            }
            let thick = (st * sz).max(1.0);
            if run.style.deco.underline {
                if let Some(p) = rect_path(x0, line.baseline - uo * sz - thick / 2.0, x1 - x0, thick) {
                    target.fill_path(&p, &solid(run.style.color), FillRule::Winding, ts, clip);
                }
            }
            if run.style.deco.line_through {
                if let Some(p) = rect_path(x0, line.baseline - so * sz - thick / 2.0, x1 - x0, thick) {
                    target.fill_path(&p, &solid(run.style.color), FillRule::Winding, ts, clip);
                }
            }
        }
    }
}

/// Consecutive glyph groups sharing a run: (run index, x0, x1).
fn segments(glyphs: &[cosmic_text::LayoutGlyph], shift: f32) -> Vec<(usize, f32, f32)> {
    let mut out: Vec<(usize, f32, f32)> = vec![];
    for g in glyphs {
        match out.last_mut() {
            Some(l) if l.0 == g.metadata => {
                l.1 = l.1.min(g.x - shift);
                l.2 = l.2.max(g.x - shift + g.w);
            }
            _ => out.push((g.metadata, g.x - shift, g.x - shift + g.w)),
        }
    }
    out
}

fn draw_glyphs(lines: &[crate::text::LineInfo], runs: &[crate::text::Run], eng: &mut TextEngine, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>, force: Option<Rgba>) {
    for line in lines {
        for g in line.glyphs {
            let Some(run) = runs.get(g.metadata) else { continue };
            let gx = g.x - line.x_shift + g.font_size * g.x_offset;
            let gy = line.baseline + g.y - g.font_size * g.y_offset;
            #[cfg(feature = "emoji")]
            if crate::emoji::draw_color_glyph(eng, g, target, ts.pre_translate(gx, gy), clip, force) {
                continue; // emoji: COLR / bitmap color glyph
            }
            let Some(path) = eng.glyph_path(g) else { continue };
            let paint = solid(force.unwrap_or(run.style.color));
            let gts = ts.pre_translate(gx, gy);
            #[cfg(feature = "text-extra")]
            let (gts, extra_bold) = {
                // text-extra: synthetic italic (skew) and bold (outline stroke) when the face is missing
                let (it, bd) = crate::textx::needs(eng, g.font_id, run.style.italic, run.style.weight, run.style.tx2.as_deref());
                (if it { gts.pre_concat(crate::textx::skew()) } else { gts }, bd)
            };
            let stroke = force.is_none() && run.style.fx.stroke_w > 0.0; // textfx: -webkit-text-stroke
            if stroke && run.style.fx.stroke_first {
                crate::textfx::stroke_glyph(target, gts, clip, &path, &run.style.fx, run.style.color);
            }
            target.fill_path(&path, &paint, FillRule::Winding, gts, clip);
            #[cfg(feature = "text-extra")]
            if extra_bold {
                let st = tiny_skia::Stroke { width: (g.font_size * 0.035).max(0.3), line_join: tiny_skia::LineJoin::Round, ..Default::default() };
                target.stroke_path(&path, &paint, &st, gts, clip);
            }
            if stroke && !run.style.fx.stroke_first {
                crate::textfx::stroke_glyph(target, gts, clip, &path, &run.style.fx, run.style.color);
            }
        }
    }
}
