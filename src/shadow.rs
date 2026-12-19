//! box-shadow / text-shadow parsing and a gaussian-ish blur (3 box-blur passes).

use crate::css::{LenCtx, Rgba, parse_color, parse_px, split_top};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
    pub inset: bool,
}

/// Parses a comma separated shadow list. `none` -> empty. Invalid entries are skipped.
pub fn parse_shadows(value: &str, ctx: &LenCtx, current: Rgba) -> Vec<Shadow> {
    let mut out = Vec::new();
    if value.trim().eq_ignore_ascii_case("none") {
        return out;
    }
    for item in split_top(value, ',') {
        let mut nums: Vec<f32> = vec![];
        let mut color = None;
        let mut inset = false;
        let mut ok = true;
        for tok in split_top(item, ' ') {
            if tok.eq_ignore_ascii_case("inset") {
                inset = true;
            } else if let Some(px) = parse_px(tok, ctx) {
                nums.push(px);
            } else if let Some(c) = parse_color(tok, current) {
                color = Some(c);
            } else {
                ok = false;
            }
        }
        if !ok || nums.len() < 2 || nums.len() > 4 {
            continue;
        }
        out.push(Shadow {
            x: nums[0],
            y: nums[1],
            blur: nums.get(2).copied().unwrap_or(0.0).max(0.0),
            spread: nums.get(3).copied().unwrap_or(0.0),
            color: color.unwrap_or(current),
            inset,
        });
    }
    out
}

/// Box-blur window sizes approximating a gaussian of the given sigma with 3 passes.
fn box_sizes(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n) / (-4.0 * wl as f32 - 4.0)).round();
    let mut out = [0usize; 3];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (if (i as f32) < m { wl } else { wu }).max(1) as usize;
    }
    out
}

fn box_blur_line(src: &[u8], dst: &mut [u8], stride: usize, count: usize, radius: usize) {
    // Sliding window over `count` samples spaced by `stride`; samples outside are zero.
    let win = (2 * radius + 1) as u32;
    let mut acc: u32 = 0;
    for i in 0..=radius.min(count.saturating_sub(1)) {
        acc += src[i * stride] as u32;
    }
    for i in 0..count {
        dst[i * stride] = ((acc + win / 2) / win) as u8;
        let add = i + radius + 1;
        if add < count {
            acc += src[add * stride] as u32;
        }
        if i >= radius {
            acc -= src[(i - radius) * stride] as u32;
        }
    }
}

/// Blurs a single-channel buffer in place. `sigma` in pixels.
pub fn blur_alpha(buf: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    for size in box_sizes(sigma) {
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        for y in 0..h {
            box_blur_line(&buf[y * w..(y + 1) * w], &mut tmp[y * w..(y + 1) * w], 1, w, r);
        }
        for x in 0..w {
            box_blur_line(&tmp[x..], &mut buf[x..], w, h, r);
        }
    }
}

/// Extracts alpha from a pixmap, blurs it and returns a premultiplied pixmap tinted with `color`.
pub fn blur_tint(src: &Pixmap, sigma: f32, color: Rgba) -> Pixmap {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let mut alpha: Vec<u8> = src.data().chunks_exact(4).map(|p| p[3]).collect();
    blur_alpha(&mut alpha, w, h, sigma);
    let mut out = Pixmap::new(w as u32, h as u32).expect("non-empty pixmap");
    let (cr, cg, cb) = (color.r, color.g, color.b);
    for (px, &a) in out.data_mut().chunks_exact_mut(4).zip(alpha.iter()) {
        let af = a as f32 / 255.0 * color.a;
        px[0] = (cr * af * 255.0 + 0.5) as u8;
        px[1] = (cg * af * 255.0 + 0.5) as u8;
        px[2] = (cb * af * 255.0 + 0.5) as u8;
        px[3] = (af * 255.0 + 0.5) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> LenCtx {
        LenCtx { font_size: 16.0, root_font_size: 16.0, vw: 100.0, vh: 100.0 }
    }

    #[test]
    fn parses() {
        let s = parse_shadows("0 10px 30px rgba(0,0,0,.4), inset 2px 2px 0 1px red", &ctx(), Rgba::BLACK);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].x, s[0].y, s[0].blur), (0.0, 10.0, 30.0));
        assert!(s[1].inset && s[1].spread == 1.0);
        assert!(parse_shadows("none", &ctx(), Rgba::BLACK).is_empty());
        assert!(parse_shadows("bogus", &ctx(), Rgba::BLACK).is_empty());
    }

    #[test]
    fn blur_conserves_mass_and_spreads() {
        let (w, h) = (41, 41);
        let mut buf = vec![0u8; w * h];
        for y in 18..23 {
            for x in 18..23 {
                buf[y * w + x] = 255;
            }
        }
        let before: u32 = buf.iter().map(|&v| v as u32).sum();
        blur_alpha(&mut buf, w, h, 3.0);
        let after: u32 = buf.iter().map(|&v| v as u32).sum();
        assert!((after as f32 - before as f32).abs() / (before as f32) < 0.05, "{before} vs {after}");
        assert!(buf[20 * w + 20] < 255 && buf[20 * w + 14] > 0);
        // symmetric
        assert!((buf[20 * w + 14] as i32 - buf[20 * w + 26] as i32).abs() <= 2);
    }
}
