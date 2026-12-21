//! Borders (double/groove/ridge/inset/outset, per-side dashed/dotted, `border-image`), `outline`, stacking helpers,
//! `position: fixed` and miscellaneous accepted-or-light properties. All style data lives in `Style::ext`.

use crate::css::{parse_color, parse_len, parse_number, parse_px, split_function, split_top, Len, LenCtx, Rgba};
use crate::gradient::{self, Gradient};
use crate::layout::LBox;
use crate::paint::{has_radius, mask_from_path, rect_path, resolve_radii, rrect_path, shrink_radii, solid, Painter, Radii};
use crate::style::{BorderStyle, Style};
use crate::transform3d::T3;
use std::rc::Rc;
use tiny_skia::{FillRule, FilterQuality, LineCap, Mask, Paint, PathBuilder, Pattern, Pixmap, SpreadMode, Stroke, StrokeDash, Transform};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rep {
    Stretch,
    Repeat,
    Round,
    Space,
}

#[derive(Clone, Debug)]
pub enum BiSource {
    Gradient(Gradient),
    Url(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bw {
    Mul(f32),
    Len(Len),
    Auto,
}

#[derive(Clone, Debug)]
pub struct BorderImage {
    pub src: Option<BiSource>,
    /// slice: (value, is_percent)
    pub slice: [(f32, bool); 4],
    pub fill: bool,
    pub width: [Bw; 4],
    /// outset: (value, is_multiplier)
    pub outset: [(f32, bool); 4],
    pub repeat: (Rep, Rep),
}

impl Default for BorderImage {
    fn default() -> Self {
        BorderImage { src: None, slice: [(100.0, true); 4], fill: false, width: [Bw::Mul(1.0); 4], outset: [(0.0, true); 4], repeat: (Rep::Stretch, Rep::Stretch) }
    }
}

#[derive(Clone, Debug)]
pub struct Ext {
    pub outline_w: f32,
    pub outline_style: BorderStyle,
    pub outline_color: Option<Rgba>,
    pub outline_offset: f32,
    pub bimg: BorderImage,
    pub fixed: bool,
    pub stacking: bool,
    pub pixelated: bool,
    /// border sides whose color is `currentcolor` (resolved after the whole cascade, so `color` may come later)
    pub border_cc: [bool; 4],
    pub t3: T3,
}

impl Default for Ext {
    fn default() -> Self {
        Ext {
            outline_w: 3.0,
            outline_style: BorderStyle::None,
            outline_color: None,
            outline_offset: 0.0,
            bimg: BorderImage::default(),
            fixed: false,
            stacking: false,
            pixelated: false,
            border_cc: [false; 4],
            t3: T3::default(),
        }
    }
}

/// Mutable access to the style's extension block (allocated on first use).
pub fn ext(s: &mut Style) -> &mut Ext {
    Rc::make_mut(s.ext.get_or_insert_with(|| Rc::new(Ext::default())))
}

pub fn forms_stacking_context(s: &Style) -> bool {
    s.opacity < 1.0 || !s.transform.is_empty() || s.ext.as_ref().is_some_and(|e| e.stacking || e.t3.has_ops() || e.t3.preserve3d)
}

fn border_style_of(t: &str) -> Option<BorderStyle> {
    Some(match t {
        "none" | "hidden" => BorderStyle::None,
        "solid" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        "groove" => BorderStyle::Groove,
        "ridge" => BorderStyle::Ridge,
        "inset" => BorderStyle::Inset,
        "outset" => BorderStyle::Outset,
        _ => return None,
    })
}

fn width_of(t: &str, lctx: &LenCtx) -> Option<f32> {
    match t {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        o => parse_px(o, lctx).filter(|v| *v >= 0.0),
    }
}

/// Property hook; returns true when the declaration is fully handled here.
pub fn apply(s: &mut Style, name: &str, v: &str, lctx: &LenCtx) -> bool {
    if crate::transform3d::apply(s, name, v, lctx) {
        return true;
    }
    let lv = v.trim().to_ascii_lowercase();
    if name.starts_with("border-") || name == "border" {
        track_current_color(s, name, &lv, lctx);
    }
    match name {
        "outline" => {
            let (mut w, mut st, mut col) = (None, None, None);
            let mut auto = false;
            for t in split_top(&lv, ' ') {
                if t == "auto" {
                    auto = true;
                    st = Some(BorderStyle::Solid);
                } else if let Some(x) = border_style_of(t) {
                    st = Some(x);
                } else if let Some(x) = width_of(t, lctx) {
                    w = Some(x);
                } else if t == "currentcolor" {
                    col = None;
                } else if let Some(c) = parse_color(t, s.color) {
                    col = Some(c);
                } else {
                    return true;
                }
            }
            let _ = auto;
            let e = ext(s);
            e.outline_style = st.unwrap_or(BorderStyle::None);
            e.outline_w = w.unwrap_or(3.0);
            e.outline_color = col;
            true
        }
        "outline-style" => {
            let st = if lv == "auto" { Some(BorderStyle::Solid) } else { border_style_of(&lv) };
            if let Some(st) = st {
                ext(s).outline_style = st;
            }
            true
        }
        "outline-width" => {
            if let Some(w) = width_of(&lv, lctx) {
                ext(s).outline_w = w;
            }
            true
        }
        "outline-color" => {
            if let Some(c) = parse_color(&lv, s.color) {
                ext(s).outline_color = Some(c);
            }
            true
        }
        "outline-offset" => {
            if let Some(o) = parse_px(&lv, lctx) {
                ext(s).outline_offset = o;
            }
            true
        }
        "border-image" => {
            let mut bi = BorderImage::default();
            if lv != "none" {
                parse_border_image(&mut bi, v, lctx, s.color);
            }
            ext(s).bimg = bi;
            true
        }
        "border-image-source" => {
            let src = parse_source(v, lctx, s.color);
            ext(s).bimg.src = src;
            true
        }
        "border-image-slice" => {
            let mut bi = std::mem::take(&mut ext(s).bimg);
            parse_slice(&mut bi, &lv);
            ext(s).bimg = bi;
            true
        }
        "border-image-width" => {
            let mut bi = std::mem::take(&mut ext(s).bimg);
            parse_bi_width(&mut bi, &lv, lctx);
            ext(s).bimg = bi;
            true
        }
        "border-image-outset" => {
            let mut bi = std::mem::take(&mut ext(s).bimg);
            parse_bi_outset(&mut bi, &lv, lctx);
            ext(s).bimg = bi;
            true
        }
        "border-image-repeat" => {
            let mut bi = std::mem::take(&mut ext(s).bimg);
            parse_bi_repeat(&mut bi, &lv);
            ext(s).bimg = bi;
            true
        }
        "position" => {
            if lv == "fixed" || s.ext.as_ref().is_some_and(|e| e.fixed) {
                ext(s).fixed = lv == "fixed";
            }
            false
        }
        "isolation" => {
            ext(s).stacking = lv == "isolate";
            true
        }
        "will-change" => {
            ext(s).stacking = lv.contains("transform") || lv.contains("opacity") || lv.contains("filter") || lv.contains("perspective");
            true
        }
        "filter" | "backdrop-filter" | "mix-blend-mode" | "clip-path" | "mask" | "mask-image" => {
            if lv != "none" {
                ext(s).stacking = true;
            }
            false
        }
        "image-rendering" => {
            ext(s).pixelated = matches!(lv.as_str(), "pixelated" | "crisp-edges" | "-webkit-optimize-contrast");
            true
        }
        "pointer-events" | "resize" | "cursor" | "user-select" | "-webkit-user-select" | "appearance" | "-webkit-appearance" | "overflow-clip-margin" | "touch-action"
        | "caret-color" | "accent-color" | "scroll-behavior" | "scroll-snap-type" | "scroll-snap-align" | "overscroll-behavior" | "scrollbar-width" | "scrollbar-color"
        | "contain" | "content-visibility" | "-webkit-tap-highlight-color" => true,
        _ => false,
    }
}

/// Remembers which border sides use `currentcolor` (explicitly or by omission in a shorthand).
fn track_current_color(s: &mut Style, name: &str, lv: &str, lctx: &LenCtx) {
    let side = |n: &str| ["top", "right", "bottom", "left"].iter().position(|x| n.contains(x));
    let toks = split_top(lv, ' ');
    let is_cc = |t: &str| t == "currentcolor";
    let upd: Vec<(usize, bool)> = match name {
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let has_color = toks.iter().any(|t| !is_cc(t) && width_of(t, lctx).is_none() && border_style_of(t).is_none() && parse_color(t, s.color).is_some());
            let sides: Vec<usize> = if name == "border" { vec![0, 1, 2, 3] } else { side(name).into_iter().collect() };
            sides.into_iter().map(|i| (i, !has_color)).collect()
        }
        "border-color" => {
            let t: Vec<bool> = toks.iter().map(|t| is_cc(t)).collect();
            match t.len() {
                1 => (0..4).map(|i| (i, t[0])).collect(),
                2 => vec![(0, t[0]), (1, t[1]), (2, t[0]), (3, t[1])],
                3 => vec![(0, t[0]), (1, t[1]), (2, t[2]), (3, t[1])],
                4 => (0..4).map(|i| (i, t[i])).collect(),
                _ => vec![],
            }
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => side(name).map(|i| (i, is_cc(lv))).into_iter().collect(),
        _ => vec![],
    };
    if upd.is_empty() {
        return;
    }
    if !upd.iter().any(|u| u.1) && s.ext.as_ref().is_none_or(|e| !e.border_cc.iter().any(|&b| b)) {
        return;
    }
    let e = ext(s);
    for (i, f) in upd {
        e.border_cc[i] = f;
    }
}

/// Called once the cascade for an element is complete.
pub fn finish(s: &mut Style) {
    if let Some(e) = &s.ext {
        if e.border_cc.iter().any(|&b| b) {
            let cc = e.border_cc;
            let c = s.color;
            for i in 0..4 {
                if cc[i] {
                    s.border_color[i] = c;
                }
            }
        }
    }
}

fn parse_source(v: &str, lctx: &LenCtx, cur: Rgba) -> Option<BiSource> {
    let v = v.trim();
    let (name, args) = split_function(v)?;
    if name == "url" {
        return Some(BiSource::Url(args.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string()));
    }
    if gradient::is_gradient_fn(&name) {
        return gradient::parse_gradient(v, lctx, cur).map(BiSource::Gradient);
    }
    None
}

fn box4<T: Copy>(v: Vec<T>) -> Option<[T; 4]> {
    match v.len() {
        1 => Some([v[0]; 4]),
        2 => Some([v[0], v[1], v[0], v[1]]),
        3 => Some([v[0], v[1], v[2], v[1]]),
        4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

fn parse_slice(bi: &mut BorderImage, v: &str) {
    let mut vals = vec![];
    let mut fill = false;
    for t in v.split_whitespace() {
        if t == "fill" {
            fill = true;
        } else if let Some(p) = t.strip_suffix('%') {
            match parse_number(p) {
                Some(n) => vals.push((n, true)),
                None => return,
            }
        } else if let Some(n) = parse_number(t) {
            vals.push((n, false));
        } else {
            return;
        }
    }
    if let Some(b) = box4(vals) {
        bi.slice = b;
        bi.fill = fill;
    }
}

fn parse_bi_width(bi: &mut BorderImage, v: &str, lctx: &LenCtx) {
    let mut vals = vec![];
    for t in v.split_whitespace() {
        if t == "auto" {
            vals.push(Bw::Auto);
        } else if let Some(n) = parse_number(t) {
            vals.push(Bw::Mul(n));
        } else if let Some(l) = parse_len(t, lctx) {
            vals.push(Bw::Len(l));
        } else {
            return;
        }
    }
    if let Some(b) = box4(vals) {
        bi.width = b;
    }
}

fn parse_bi_outset(bi: &mut BorderImage, v: &str, lctx: &LenCtx) {
    let mut vals = vec![];
    for t in v.split_whitespace() {
        if let Some(n) = parse_number(t) {
            vals.push((n, true));
        } else if let Some(p) = parse_px(t, lctx) {
            vals.push((p, false));
        } else {
            return;
        }
    }
    if let Some(b) = box4(vals) {
        bi.outset = b;
    }
}

fn parse_bi_repeat(bi: &mut BorderImage, v: &str) {
    let f = |t: &str| match t {
        "stretch" => Some(Rep::Stretch),
        "repeat" => Some(Rep::Repeat),
        "round" => Some(Rep::Round),
        "space" => Some(Rep::Space),
        _ => None,
    };
    let t: Vec<&str> = v.split_whitespace().collect();
    match t.as_slice() {
        [a] => {
            if let Some(a) = f(a) {
                bi.repeat = (a, a);
            }
        }
        [a, b] => {
            if let (Some(a), Some(b)) = (f(a), f(b)) {
                bi.repeat = (a, b);
            }
        }
        _ => {}
    }
}

fn parse_border_image(bi: &mut BorderImage, v: &str, lctx: &LenCtx, cur: Rgba) {
    // Put spaces around top-level slashes.
    let mut spaced = String::new();
    let mut depth = 0;
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c == '/' && depth == 0 {
            spaced.push_str(" / ");
        } else {
            spaced.push(c);
        }
    }
    let mut stage = 0;
    let (mut a, mut b, mut c, mut rep) = (String::new(), String::new(), String::new(), String::new());
    for t in split_top(&spaced, ' ') {
        let lt = t.to_ascii_lowercase();
        if t == "/" {
            stage += 1;
        } else if lt.starts_with("url(") || gradient::is_gradient_fn(split_function(t).map(|x| x.0).unwrap_or_default().as_str()) {
            bi.src = parse_source(t, lctx, cur);
        } else if matches!(lt.as_str(), "stretch" | "repeat" | "round" | "space") {
            rep.push_str(&lt);
            rep.push(' ');
        } else if lt == "fill" {
            a.push_str("fill ");
        } else if lt == "none" {
        } else {
            let tgt = match stage {
                0 => &mut a,
                1 => &mut b,
                _ => &mut c,
            };
            tgt.push_str(&lt);
            tgt.push(' ');
        }
    }
    if !a.is_empty() {
        parse_slice(bi, &a);
    }
    if !b.is_empty() {
        parse_bi_width(bi, &b, lctx);
    }
    if !c.is_empty() {
        parse_bi_outset(bi, &c, lctx);
    }
    if !rep.is_empty() {
        parse_bi_repeat(bi, &rep);
    }
}

// ---------------------------------------------------------------------------------------------
// position: fixed
// ---------------------------------------------------------------------------------------------

/// Re-anchors `position: fixed` boxes to the canvas (layout treats them as absolute in their parent).
pub fn fix_fixed(boxes: &mut [LBox], root: usize, cw: f32, ch: f32) {
    if !boxes.iter().any(|b| b.style.ext.as_ref().is_some_and(|e| e.fixed)) {
        return;
    }
    fn rec(boxes: &mut [LBox], i: usize, ox: f32, oy: f32, cw: f32, ch: f32) {
        let (ax, ay) = (ox + boxes[i].x, oy + boxes[i].y);
        for c in boxes[i].children.clone() {
            if boxes[c].style.ext.as_ref().is_some_and(|e| e.fixed) {
                let inset = boxes[c].style.inset;
                let (w, h) = (boxes[c].w, boxes[c].h);
                if let Some(l) = inset[3].resolve(cw) {
                    boxes[c].x = l - ax;
                } else if let Some(r) = inset[1].resolve(cw) {
                    boxes[c].x = cw - r - w - ax;
                }
                if let Some(t) = inset[0].resolve(ch) {
                    boxes[c].y = t - ay;
                } else if let Some(b) = inset[2].resolve(ch) {
                    boxes[c].y = ch - b - h - ay;
                }
            }
            rec(boxes, c, ax, ay, cw, ch);
        }
    }
    rec(boxes, root, 0.0, 0.0, cw, ch);
}

// ---------------------------------------------------------------------------------------------
// Colors
// ---------------------------------------------------------------------------------------------

fn dark(c: Rgba) -> Rgba {
    let (r, g, b) = (c.r, c.g, c.b);
    let v = r.max(g).max(b);
    if v == 0.0 {
        return Rgba { r: 0.329, g: 0.329, b: 0.329, a: c.a };
    }
    let m = ((v - 0.33) / v).max(0.0);
    Rgba { r: r * m, g: g * m, b: b * m, a: c.a }
}

fn light(c: Rgba) -> Rgba {
    let (r, g, b) = (c.r, c.g, c.b);
    let v = r.max(g).max(b);
    if v == 0.0 {
        return Rgba { r: 0.659, g: 0.659, b: 0.659, a: c.a };
    }
    let m = (v + 0.33).min(1.0) / v;
    Rgba { r: (r * m).min(1.0), g: (g * m).min(1.0), b: (b * m).min(1.0), a: c.a }
}

fn shade(c: Rgba, darker: bool) -> Rgba {
    if darker { dark(c) } else { light(c) }
}

/// Is `style` on `side` (0 top,1 right,2 bottom,3 left) the darker variant for inset-like rendering?
fn side_darker(inset_like: bool, side: usize) -> bool {
    (side == 0 || side == 3) == inset_like
}

// ---------------------------------------------------------------------------------------------
// Painting
// ---------------------------------------------------------------------------------------------

fn dash_pattern(style: BorderStyle, width: f32, len: f32, closed: bool) -> (Vec<f32>, LineCap) {
    let w = width.max(0.5);
    if style == BorderStyle::Dotted {
        // round dots, spacing ~2w, fitted to the length
        let period = 2.0 * w;
        let n = (len / period).round().max(1.0);
        let gap = if closed { len / n - 0.001 } else if n > 1.0 { (len - w) / (n - 1.0) - 0.001 } else { period };
        return (vec![0.001, gap.max(0.01)], LineCap::Round);
    }
    let (dash, gap) = if w >= 3.0 { (2.0 * w, w) } else { (3.0 * w, 2.0 * w) };
    let n = if closed { (len / (dash + gap)).round().max(1.0) } else { ((len + gap) / (dash + gap)).round().max(1.0) };
    let g = if closed { len / n - dash } else if n > 1.0 { (len - n * dash) / (n - 1.0) } else { gap };
    (vec![dash, g.max(0.01)], LineCap::Butt)
}

impl Painter<'_> {
    /// Handles every border that the plain solid/uniform fast path cannot. Returns true when painted.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_border_ext(&mut self, s: &Style, w: f32, h: f32, bw: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) -> bool {
        if let Some(e) = &s.ext {
            if e.bimg.src.is_some() {
                self.paint_border_image(s, &e.bimg, w, h, bw, target, ts, clip);
                return true;
            }
        }
        let fancy = |st: BorderStyle| matches!(st, BorderStyle::Double | BorderStyle::Groove | BorderStyle::Ridge | BorderStyle::Inset | BorderStyle::Outset);
        let dashy = |st: BorderStyle| matches!(st, BorderStyle::Dashed | BorderStyle::Dotted);
        let any_fancy = s.border_style.iter().any(|&x| fancy(x));
        let uniform = (1..4).all(|i| bw[i] == bw[0] && s.border_color[i] == s.border_color[0] && s.border_style[i] == s.border_style[0]);
        let mixed_dash = s.border_style.iter().any(|&x| dashy(x));
        let _ = uniform;
        if !any_fancy && !mixed_dash {
            return false;
        }
        self.paint_sides(s, w, h, bw, radii, target, ts, clip);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_sides(&mut self, s: &Style, w: f32, h: f32, bw: [f32; 4], radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        let (tw, th) = (target.width(), target.height());
        let rounded = has_radius(radii);
        // geometry at fraction f of the border width (0 = outer edge, 1 = inner edge)
        let rect_at = |f: f32| (f * bw[3], f * bw[0], (w - f * (bw[1] + bw[3])).max(0.0), (h - f * (bw[0] + bw[2])).max(0.0));
        let radii_at = |f: f32| shrink_radii(radii, f * bw[0], f * bw[1], f * bw[2], f * bw[3]);
        let poly = |i: usize, fa: f32, fb: f32| -> [(f32, f32); 4] {
            let (la, ta, ra, ba) = (fa * bw[3], fa * bw[0], w - fa * bw[1], h - fa * bw[2]);
            let (lb, tb, rb, bb) = (fb * bw[3], fb * bw[0], w - fb * bw[1], h - fb * bw[2]);
            match i {
                0 => [(la, ta), (ra, ta), (rb, tb), (lb, tb)],
                1 => [(ra, ta), (ra, ba), (rb, bb), (rb, tb)],
                2 => [(la, ba), (ra, ba), (rb, bb), (lb, bb)],
                _ => [(la, ta), (la, ba), (lb, bb), (lb, tb)],
            }
        };
        let poly_path = |p: [(f32, f32); 4]| {
            let mut pb = PathBuilder::new();
            pb.move_to(p[0].0, p[0].1);
            for q in &p[1..] {
                pb.line_to(q.0, q.1);
            }
            pb.close();
            pb.finish()
        };
        for i in 0..4 {
            let st = s.border_style[i];
            if bw[i] <= 0.0 || st == BorderStyle::None || s.border_color[i].a <= 0.0 {
                continue;
            }
            let col = s.border_color[i];
            // Region of the whole side as a clip mask. Square corners: the band from the outer to the inner edge. Rounded
            // corners: the border curves inward past that band, so the region is the whole wedge between the two corner
            // mitre lines, extended until they meet in the middle of the box.
            let reach = if rounded {
                let kx = if bw[1] + bw[3] > 0.0 { w / (bw[1] + bw[3]) } else { f32::MAX };
                let ky = if bw[0] + bw[2] > 0.0 { h / (bw[0] + bw[2]) } else { f32::MAX };
                kx.min(ky).max(1.0)
            } else {
                1.0
            };
            let side_full = poly_path(poly(i, 0.0, reach));
            let Some(side_full) = side_full else { continue };
            let side_mask = mask_from_path(clip, &side_full, ts, tw, th);
            // band between fractions fa..fb of this side
            let band = |this: &mut Pixmap, fa: f32, fb: f32, c: Rgba| {
                if fb <= fa {
                    return;
                }
                if !rounded {
                    if let Some(p) = poly_path(poly(i, fa, fb)) {
                        this.fill_path(&p, &solid(c), FillRule::Winding, ts, clip);
                    }
                    return;
                }
                let mut pb = PathBuilder::new();
                let (ax, ay, aw, ah) = rect_at(fa);
                if let Some(p) = rrect_path(ax, ay, aw, ah, &radii_at(fa)) {
                    pb.push_path(&p);
                }
                let (bx, by, bw_, bh) = rect_at(fb);
                if bw_ > 0.0 && bh > 0.0 {
                    if let Some(p) = rrect_path(bx, by, bw_, bh, &radii_at(fb)) {
                        pb.push_path(&p);
                    }
                }
                if let (Some(ring), Some(m)) = (pb.finish(), side_mask.as_ref()) {
                    this.fill_path(&ring, &solid(c), FillRule::EvenOdd, ts, Some(m));
                }
            };
            match st {
                BorderStyle::Solid => band(target, 0.0, 1.0, col),
                BorderStyle::Inset | BorderStyle::Outset => band(target, 0.0, 1.0, shade(col, side_darker(st == BorderStyle::Inset, i))),
                BorderStyle::Double => {
                    if bw[i] < 3.0 {
                        band(target, 0.0, 1.0, col);
                    } else {
                        band(target, 0.0, 1.0 / 3.0, col);
                        band(target, 2.0 / 3.0, 1.0, col);
                    }
                }
                BorderStyle::Groove | BorderStyle::Ridge => {
                    let g = st == BorderStyle::Groove;
                    if bw[i] < 2.0 {
                        // too thin to split: Chrome falls back to inset/outset look
                        band(target, 0.0, 1.0, shade(col, side_darker(g, i)));
                    } else {
                        band(target, 0.0, 0.5, shade(col, side_darker(g, i)));
                        band(target, 0.5, 1.0, shade(col, !side_darker(g, i)));
                    }
                }
                BorderStyle::Dashed | BorderStyle::Dotted => {
                    let b = bw[i];
                    // centerline of this side
                    let mut pb = PathBuilder::new();
                    let (len, closed);
                    if rounded {
                        let (x, y, ww, hh) = rect_at(0.5);
                        let mid = radii_at(0.5);
                        let Some(p) = rrect_path(x, y, ww, hh, &mid) else { continue };
                        // true length of the rounded centerline: each corner swaps its two straight pieces for a quarter ellipse
                        let mut l = 2.0 * (ww + hh);
                        for &(rx, ry) in mid.iter() {
                            if rx > 0.0 && ry > 0.0 {
                                l += std::f32::consts::FRAC_PI_2 * ((rx * rx + ry * ry) / 2.0).sqrt() - (rx + ry);
                            }
                        }
                        len = l.max(1.0);
                        closed = true;
                        pb.push_path(&p);
                    } else {
                        let (x, y, ww, hh) = rect_at(0.5);
                        let (a, bb) = match i {
                            0 => ((0.0, y), (w, y)),
                            1 => ((x + ww, 0.0), (x + ww, h)),
                            2 => ((0.0, y + hh), (w, y + hh)),
                            _ => ((x, 0.0), (x, h)),
                        };
                        len = ((bb.0 - a.0).abs() + (bb.1 - a.1).abs()).max(0.0);
                        closed = false;
                        pb.move_to(a.0, a.1);
                        pb.line_to(bb.0, bb.1);
                    }
                    let Some(path) = pb.finish() else { continue };
                    let (pat, cap) = dash_pattern(st, b, len, closed);
                    let stroke = Stroke { width: b, line_cap: cap, dash: StrokeDash::new(pat, 0.0), ..Stroke::default() };
                    if let Some(m) = side_mask.as_ref() {
                        target.stroke_path(&path, &solid(col), &stroke, ts, Some(m));
                    }
                }
                BorderStyle::None => {}
            }
        }
    }

    /// `outline`, painted after the element's content.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_outline(&mut self, s: &Style, w: f32, h: f32, radii: &Radii, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        let Some(e) = &s.ext else { return };
        if e.outline_style == BorderStyle::None || e.outline_w <= 0.0 || !s.visible {
            return;
        }
        let col = e.outline_color.unwrap_or(s.color);
        if col.a <= 0.0 {
            return;
        }
        let (ow, off) = (e.outline_w, e.outline_offset);
        // outer edge grows by offset + width; radii grow with it (only where already rounded)
        let grow = |g: f32| -> Radii {
            let mut r = *radii;
            for c in r.iter_mut() {
                if c.0 > 0.0 && c.1 > 0.0 {
                    c.0 = (c.0 + g).max(0.0);
                    c.1 = (c.1 + g).max(0.0);
                } else {
                    *c = (0.0, 0.0);
                }
            }
            r
        };
        let ring = |g0: f32, g1: f32| {
            // area between boxes grown by g1 (outer) and g0 (inner)
            let mut pb = PathBuilder::new();
            if let Some(p) = rrect_path(-g1, -g1, w + 2.0 * g1, h + 2.0 * g1, &grow(g1)) {
                pb.push_path(&p);
            }
            if w + 2.0 * g0 > 0.0 && h + 2.0 * g0 > 0.0 {
                if let Some(p) = rrect_path(-g0, -g0, w + 2.0 * g0, h + 2.0 * g0, &grow(g0)) {
                    pb.push_path(&p);
                }
            }
            pb.finish()
        };
        match e.outline_style {
            BorderStyle::Dashed | BorderStyle::Dotted => {
                let g = off + ow / 2.0;
                let Some(p) = rrect_path(-g, -g, w + 2.0 * g, h + 2.0 * g, &grow(g)) else { return };
                let (pat, cap) = dash_pattern(e.outline_style, ow, 2.0 * (w + h + 4.0 * g), true);
                let stroke = Stroke { width: ow, line_cap: cap, dash: StrokeDash::new(pat, 0.0), ..Stroke::default() };
                target.stroke_path(&p, &solid(col), &stroke, ts, clip);
            }
            BorderStyle::Double if ow >= 3.0 => {
                for (a, b) in [(0.0, 1.0 / 3.0), (2.0 / 3.0, 1.0)] {
                    if let Some(p) = ring(off + ow * a, off + ow * b) {
                        target.fill_path(&p, &solid(col), FillRule::EvenOdd, ts, clip);
                    }
                }
            }
            _ => {
                if let Some(p) = ring(off, off + ow) {
                    target.fill_path(&p, &solid(col), FillRule::EvenOdd, ts, clip);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_border_image(&mut self, s: &Style, bi: &BorderImage, w: f32, h: f32, bw: [f32; 4], target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
        let Some(src) = &bi.src else { return };
        let sc = self.scale;
        // border image area = border box grown by outset
        let out: Vec<f32> = (0..4).map(|i| if bi.outset[i].1 { bi.outset[i].0 * bw[i] } else { bi.outset[i].0 }).collect();
        let (ax, ay, aw, ah) = (-out[3], -out[0], w + out[1] + out[3], h + out[0] + out[2]);
        if aw <= 0.0 || ah <= 0.0 {
            return;
        }
        // source pixmap and its size in slice units
        let lctx = LenCtx { font_size: s.font_size, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
        let (pm, unit) = match src {
            BiSource::Url(u) => {
                let Some(d) = self.load_image(u) else { return };
                let Some(pm) = d.to_pixmap(None) else { return };
                (pm, 1.0f32)
            }
            BiSource::Gradient(g) => {
                let (pw, ph) = ((aw * sc).ceil().max(1.0) as u32, (ah * sc).ceil().max(1.0) as u32);
                let Some(mut pm) = Pixmap::new(pw, ph) else { return };
                let Some(shader) = gradient::build_shader(g, aw, ah, &lctx) else { return };
                let paint = Paint { shader, anti_alias: true, ..Paint::default() };
                if let Some(r) = rect_path(0.0, 0.0, aw, ah) {
                    pm.fill_path(&r, &paint, FillRule::Winding, Transform::from_scale(sc, sc), None);
                }
                (pm, sc)
            }
        };
        let (iw, ih) = (pm.width() as f32 / unit, pm.height() as f32 / unit); // slice units
        let sl: Vec<f32> = (0..4)
            .map(|i| {
                let (v, pct) = bi.slice[i];
                let base = if i % 2 == 0 { ih } else { iw };
                (if pct { v / 100.0 * base } else { v }).clamp(0.0, base)
            })
            .collect();
        // destination widths
        let mut dw: Vec<f32> = (0..4)
            .map(|i| match bi.width[i] {
                Bw::Mul(m) => m * bw[i],
                Bw::Len(l) => l.resolve(if i % 2 == 0 { ah } else { aw }).unwrap_or(0.0),
                Bw::Auto => sl[i],
            })
            .collect();
        let f = (aw / (dw[1] + dw[3]).max(1e-6)).min(ah / (dw[0] + dw[2]).max(1e-6)).min(1.0);
        if f < 1.0 {
            for v in dw.iter_mut() {
                *v *= f;
            }
        }
        let (t, r, b, l) = (dw[0], dw[1], dw[2], dw[3]);
        let (st, sr, sb, sl_) = (sl[0], sl[1], sl[2], sl[3]);
        // columns / rows: (dest start, dest size, src start, src size) in dest / slice units
        let cols = [(ax, l, 0.0, sl_), (ax + l, aw - l - r, sl_, iw - sl_ - sr), (ax + aw - r, r, iw - sr, sr)];
        let rows = [(ay, t, 0.0, st), (ay + t, ah - t - b, st, ih - st - sb), (ay + ah - b, b, ih - sb, sb)];
        for (ri, row) in rows.iter().enumerate() {
            for (ci, col) in cols.iter().enumerate() {
                if ri == 1 && ci == 1 && !bi.fill {
                    continue;
                }
                let (dx, dwid, sx, swid) = *col;
                let (dy, dhei, sy, shei) = *row;
                if dwid <= 0.0 || dhei <= 0.0 || swid <= 0.0 || shei <= 0.0 {
                    continue;
                }
                let px = |v: f32| (v * unit).round() as i32;
                let (cx0, cy0) = (px(sx).max(0), px(sy).max(0));
                let (cx1, cy1) = (px(sx + swid).min(pm.width() as i32), px(sy + shei).min(pm.height() as i32));
                if cx1 <= cx0 || cy1 <= cy0 {
                    continue;
                }
                let Some(piece) = crop(&pm, cx0 as u32, cy0 as u32, (cx1 - cx0) as u32, (cy1 - cy0) as u32) else { continue };
                // natural tile size in dest units: scale so that the cross axis matches the destination band
                let (mut tw_, mut th_) = (dwid, dhei);
                let (rx, ry) = (if ci == 1 { bi.repeat.0 } else { Rep::Stretch }, if ri == 1 { bi.repeat.1 } else { Rep::Stretch });
                if ri == 1 && ci == 1 {
                    tw_ = swid;
                    th_ = shei;
                } else if ri != 1 && ci == 1 {
                    // top / bottom edge: scale by band height
                    th_ = dhei;
                    tw_ = swid * (dhei / shei);
                } else if ri == 1 && ci != 1 {
                    tw_ = dwid;
                    th_ = shei * (dwid / swid);
                }
                let xs = tiles(dx, dwid, tw_, rx);
                let ys = tiles(dy, dhei, th_, ry);
                for &(ty, thh) in &ys {
                    for &(tx, tww) in &xs {
                        let m = Transform::from_translate(tx, ty).pre_scale(tww / piece.width() as f32, thh / piece.height() as f32);
                        let paint = Paint {
                            shader: Pattern::new(piece.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, m),
                            anti_alias: false,
                            ..Paint::default()
                        };
                        let (x0, y0) = (tx.max(dx), ty.max(dy));
                        let (x1, y1) = ((tx + tww).min(dx + dwid), (ty + thh).min(dy + dhei));
                        if let Some(p) = rect_path(x0, y0, x1 - x0, y1 - y0) {
                            target.fill_path(&p, &paint, FillRule::Winding, ts, clip);
                        }
                    }
                }
            }
        }
    }
}

/// Tile (start, size) pairs along an axis for a border-image repeat mode.
fn tiles(start: f32, len: f32, tile: f32, mode: Rep) -> Vec<(f32, f32)> {
    if tile <= 0.0 || len <= 0.0 {
        return vec![];
    }
    match mode {
        Rep::Stretch => vec![(start, len)],
        Rep::Repeat => {
            let n = (len / tile).ceil().max(1.0) as i32;
            let first = start + (len - n as f32 * tile) / 2.0;
            (0..n.min(2048)).map(|k| (first + k as f32 * tile, tile)).collect()
        }
        Rep::Round => {
            let n = (len / tile).round().max(1.0);
            let t = len / n;
            (0..n as i32).map(|k| (start + k as f32 * t, t)).collect()
        }
        Rep::Space => {
            let n = (len / tile).floor();
            if n < 1.0 {
                return vec![];
            }
            let gap = (len - n * tile) / (n + 1.0);
            (0..n as i32).map(|k| (start + gap + k as f32 * (tile + gap), tile)).collect()
        }
    }
}

fn crop(pm: &Pixmap, x: u32, y: u32, w: u32, h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(w, h)?;
    let sw = pm.width() as usize;
    for row in 0..h as usize {
        let s = ((y as usize + row) * sw + x as usize) * 4;
        let d = row * w as usize * 4;
        out.data_mut()[d..d + w as usize * 4].copy_from_slice(&pm.data()[s..s + w as usize * 4]);
    }
    Some(out)
}

#[allow(dead_code)]
fn _unused(_: &Mask, _: f32) -> Option<()> {
    let _ = resolve_radii;
    None
}

/// With a definite width (or height) and min/max on the other axis, the box keeps its definite size and the ratio only picks
/// the automatic axis (clamped); Taffy would instead transfer the clamp back to the definite axis.
pub fn fix_aspect(s: &Style, t: &mut taffy::Style) {
    let Some(r) = s.aspect_ratio.filter(|r| *r > 0.0) else { return };
    let px = |l: Len| if let Len::Px(p) = l { Some(p) } else { None };
    let clamp = |v: f32, lo: Len, hi: Len| {
        let mut v = v;
        if let Some(h) = px(hi) {
            v = v.min(h);
        }
        if let Some(l) = px(lo) {
            v = v.max(l);
        }
        v
    };
    let has = |l: Len| matches!(l, Len::Px(_));
    let dimension = taffy::Dimension::length;
    if let (Len::Px(w), Len::Auto) = (s.width, s.height) {
        if has(s.min_height) || has(s.max_height) {
            t.size.height = dimension(clamp(w / r, s.min_height, s.max_height));
            t.aspect_ratio = None;
        }
    } else if let (Len::Auto, Len::Px(h)) = (s.width, s.height) {
        if has(s.min_width) || has(s.max_width) {
            t.size.width = dimension(clamp(h * r, s.min_width, s.max_width));
            t.aspect_ratio = None;
        }
    }
}
