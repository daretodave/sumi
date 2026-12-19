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

/// Division by the window size as multiply + shift (exact for every accumulator value up to 255 * win).
#[inline(always)]
fn recip(win: u32) -> (u32, u32) {
    // 2^24 / win, rounded; acc <= 255 * win keeps acc * inv below 2^32.
    ((((1u64 << 24) + (win as u64) / 2) / win as u64) as u32, 1 << 23)
}

/// One horizontal box-blur pass over a row: sliding window, samples outside the row are zero.
fn box_blur_row(src: &[u8], dst: &mut [u8], radius: usize) {
    let count = src.len();
    let win = (2 * radius + 1) as u32;
    let (inv, rnd) = recip(win);
    let mut acc: u32 = 0;
    for &v in src.iter().take(radius + 1) {
        acc += v as u32;
    }
    for i in 0..count {
        dst[i] = ((acc * inv + rnd) >> 24) as u8;
        if i + radius + 1 < count {
            acc += src[i + radius + 1] as u32;
        }
        if i >= radius {
            acc -= src[i - radius] as u32;
        }
    }
}

/// One vertical box-blur pass. Instead of walking columns with a large stride (a cache miss per sample) it
/// slides the window down the image keeping one running sum per column, so memory is read row by row.
fn box_blur_cols(src: &[u8], dst: &mut [u8], w: usize, h: usize, radius: usize, acc: &mut Vec<u32>) {
    let win = (2 * radius + 1) as u32;
    let (inv, rnd) = recip(win);
    acc.clear();
    acc.resize(w, 0);
    for y in 0..=radius.min(h.saturating_sub(1)) {
        for (a, &v) in acc.iter_mut().zip(&src[y * w..(y + 1) * w]) {
            *a += v as u32;
        }
    }
    for y in 0..h {
        for (d, &a) in dst[y * w..(y + 1) * w].iter_mut().zip(acc.iter()) {
            *d = ((a * inv + rnd) >> 24) as u8;
        }
        let add = y + radius + 1;
        if add < h {
            for (a, &v) in acc.iter_mut().zip(&src[add * w..(add + 1) * w]) {
                *a += v as u32;
            }
        }
        if y >= radius {
            for (a, &v) in acc.iter_mut().zip(&src[(y - radius) * w..(y - radius + 1) * w]) {
                *a -= v as u32;
            }
        }
    }
}

/// Blurs a single-channel buffer in place. `sigma` in pixels.
pub fn blur_alpha(buf: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    let mut acc: Vec<u32> = Vec::new();
    for size in box_sizes(sigma) {
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        for y in 0..h {
            box_blur_row(&buf[y * w..(y + 1) * w], &mut tmp[y * w..(y + 1) * w], r);
        }
        box_blur_cols(&tmp, buf, w, h, r, &mut acc);
    }
}

/// Extracts alpha from a pixmap, blurs it and returns a premultiplied pixmap tinted with `color`.
pub fn blur_tint(src: &Pixmap, sigma: f32, color: Rgba) -> Pixmap {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let mut alpha: Vec<u8> = src.data().chunks_exact(4).map(|p| p[3]).collect();
    blur_alpha(&mut alpha, w, h, sigma);
    let mut out = Pixmap::new(w as u32, h as u32).expect("non-empty pixmap");
    // The tint colour is constant, so premultiplied RGBA for every possible alpha is a 256-entry table.
    let (cr, cg, cb) = (color.r, color.g, color.b);
    let mut lut = [[0u8; 4]; 256];
    for (a, e) in lut.iter_mut().enumerate() {
        let af = a as f32 / 255.0 * color.a;
        *e = [(cr * af * 255.0 + 0.5) as u8, (cg * af * 255.0 + 0.5) as u8, (cb * af * 255.0 + 0.5) as u8, (af * 255.0 + 0.5) as u8];
    }
    for (px, &a) in out.data_mut().chunks_exact_mut(4).zip(alpha.iter()) {
        px.copy_from_slice(&lut[a as usize]);
    }
    out
}

#[cfg(test)]
mod tests {
    /// The straightforward divide-based, column-strided blur the optimized one replaced.
    fn reference_blur(buf: &mut [u8], w: usize, h: usize, sigma: f32) {
        fn line(src: &[u8], dst: &mut [u8], stride: usize, count: usize, radius: usize) {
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
        let mut tmp = vec![0u8; buf.len()];
        for size in box_sizes(sigma) {
            let r = (size - 1) / 2;
            if r == 0 {
                continue;
            }
            for y in 0..h {
                line(&buf[y * w..(y + 1) * w], &mut tmp[y * w..(y + 1) * w], 1, w, r);
            }
            for x in 0..w {
                line(&tmp[x..], &mut buf[x..], w, h, r);
            }
        }
    }

    #[test]
    fn fast_blur_is_byte_identical_to_the_reference() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 24) as u8
        };
        for &(w, h) in &[(1usize, 1usize), (7, 3), (64, 64), (130, 41), (3, 200)] {
            for &sigma in &[0.5f32, 1.0, 2.7, 6.0, 15.0, 30.0, 64.0] {
                for pattern in 0..3 {
                    let src: Vec<u8> = (0..w * h)
                        .map(|_| match pattern {
                            0 => next(),
                            1 => 255,
                            _ => if next() < 90 { 255 } else { 0 },
                        })
                        .collect();
                    let (mut a, mut b) = (src.clone(), src.clone());
                    blur_alpha(&mut a, w, h, sigma);
                    reference_blur(&mut b, w, h, sigma);
                    assert_eq!(a, b, "{w}x{h} sigma {sigma} pattern {pattern}");
                }
            }
        }
    }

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
