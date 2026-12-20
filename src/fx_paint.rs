//! Painting hook for filter / backdrop-filter / clip-path / mask (child module of `paint`, so it can use `Painter` internals).

use super::*;
use crate::{clip, filter, mask};

impl Painter<'_> {
    /// Paints box `idx` with its effects. Returns false when the style has no active effect (caller paints normally).
    pub(super) fn paint_fx(&mut self, idx: usize, style: &Style, ts: Transform, target: &mut Pixmap, clip: Option<&Mask>) -> bool {
        let Some(fx) = style.fx.clone() else { return false };
        let legacy = fx.legacy_clip.as_ref().filter(|_| style.position == Position::Absolute);
        let has_layer = !fx.filter.is_empty() || !fx.mask.is_empty() || style.opacity < 1.0;
        if fx.clip.is_none() && legacy.is_none() && fx.backdrop.is_empty() && !has_layer {
            return false;
        }
        if style.opacity <= 0.0 {
            return true;
        }
        let (w, h, border, padding) = {
            let b = &self.tree.boxes[idx];
            (b.w, b.h, b.border, b.padding)
        };
        let (tw, th) = (target.width(), target.height());

        // clip-path (and legacy clip) become an extra clip mask for everything this box paints.
        let mut cp_mask: Option<Mask> = None;
        for cp in fx.clip.iter().chain(legacy) {
            let base = cp_mask.as_ref().or(clip);
            cp_mask = clip::clip_mask(cp, w, h, border, padding, ts, base, tw, th);
        }
        let eff: Option<&Mask> = cp_mask.as_ref().or(clip);

        if !fx.backdrop.is_empty() && style.visible && w > 0.0 && h > 0.0 {
            let radii = resolve_radii(style, w, h);
            if let Some(path) = rrect_path(0.0, 0.0, w, h, &radii) {
                if let (Some(cover), Some(bounds)) = (mask_from_path(eff, &path, ts, tw, th), device_bounds(ts, 0.0, 0.0, w, h, tw, th, 0.0, true)) {
                    filter::apply_backdrop(target, bounds, &fx.backdrop, self.scale, &cover);
                }
            }
        }

        if !has_layer {
            self.paint_content(idx, target, ts, eff, None);
            return true;
        }

        let fmargin = filter::margin(&fx.filter) * self.scale;
        let region = match self.subtree_bounds(idx, true) {
            Some(bb) => device_bounds(ts, bb[0], bb[1], bb[2] - bb[0], bb[3] - bb[1], tw, th, 2.0 + fmargin, fx.filter.is_empty()),
            None => Some((0, 0, tw, th)),
        };
        let Some((rx, ry, rw, rh)) = region else { return true };
        let Some(mut layer) = Pixmap::new(rw, rh) else { return true };
        let lts = ts.post_translate(-(rx as f32), -(ry as f32));
        self.paint_content(idx, &mut layer, lts, None, Some((rx, ry)));
        if !fx.filter.is_empty() {
            filter::apply_chain(&mut layer, &fx.filter, self.scale);
        }
        if !fx.mask.is_empty() {
            let lctx = LenCtx { font_size: style.font_size, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
            let scale = self.scale;
            let plane = mask::coverage_plane(&fx.mask, w, h, lts, rw, rh, scale, &lctx, &mut |u| self.load_image(u));
            if let Some(plane) = plane {
                for (px, &m) in layer.data_mut().chunks_exact_mut(4).zip(plane.iter()) {
                    if m == 255 {
                        continue;
                    }
                    for c in px.iter_mut() {
                        *c = ((*c as u32 * m as u32 + 127) / 255) as u8;
                    }
                }
            }
        }
        let pp = PixmapPaint { opacity: style.opacity, ..PixmapPaint::default() };
        target.draw_pixmap(rx, ry, layer.as_ref(), &pp, Transform::identity(), eff);
        true
    }

    /// Extra CSS px a box's filter chain paints beyond its subtree.
    pub(super) fn fx_grow(style: &Style) -> f32 {
        style.fx.as_ref().map_or(0.0, |f| filter::margin(&f.filter))
    }
}
