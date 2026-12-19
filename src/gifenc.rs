//! Animated GIF encoding with per-frame palettes and frame-delta optimisation.
//!
//! Each frame after the first is cropped to the bounding box of the pixels that changed relative to the
//! previous frame, and unchanged pixels inside that box are written as a transparent index (disposal
//! "keep"), which makes the LZW stream far smaller for typical UI animations. Palettes are exact when the
//! changed pixels use at most 255/256 colors (flat UI renders usually do) and median-cut quantised otherwise.

use gif::{DisposalMethod, Encoder, Frame, Repeat};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Cheap multiplicative hasher for packed RGB keys.
#[derive(Default)]
struct PixHasher(u64);

impl Hasher for PixHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = u64::from(v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type PixMap = HashMap<u32, u8, BuildHasherDefault<PixHasher>>;

#[inline]
fn pack(p: &[u8]) -> u32 {
    u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2])
}


/// Fast median-cut quantiser over a sparse 6-6-6-bit histogram. Palette entries are the exact mean of the
/// source pixels of each cell group, so flat colors that dominate a group come out (nearly) exact.
struct Quantizer {
    acc: Vec<[u32; 4]>, // per cell: count, sum r, sum g, sum b
    slot: Vec<u8>,      // per cell: palette index (valid for cells seen in the current frame)
    occupied: Vec<u32>,
}

struct Cell {
    key: u32,
    n: u32,
    mean: [f32; 3],
}

struct CutBox {
    lo: usize,
    hi: usize,
    cost: f32,
    axis: usize,
}

#[inline]
fn cell_key(p: &[u8]) -> usize {
    (usize::from(p[0] >> 2) << 12) | (usize::from(p[1] >> 2) << 6) | usize::from(p[2] >> 2)
}

fn box_stats(cells: &[Cell], lo: usize, hi: usize) -> (f32, usize) {
    let (mut n, mut m, mut m2) = (0f64, [0f64; 3], [0f64; 3]);
    for c in &cells[lo..hi] {
        let w = f64::from(c.n);
        n += w;
        for k in 0..3 {
            let v = f64::from(c.mean[k]);
            m[k] += w * v;
            m2[k] += w * v * v;
        }
    }
    let var: [f64; 3] = std::array::from_fn(|k| (m2[k] - m[k] * m[k] / n).max(0.0));
    let axis = (0..3).max_by(|&a, &b| var[a].total_cmp(&var[b])).unwrap_or(0);
    ((var[0] + var[1] + var[2]) as f32, axis)
}

impl Quantizer {
    fn new() -> Self {
        Quantizer { acc: vec![[0; 4]; 1 << 18], slot: vec![0; 1 << 18], occupied: Vec::new() }
    }

    /// Builds a palette (RGB triples, at most `cap` entries) for the given pixels and fills `slot` for their cells.
    fn build<'a>(&mut self, pixels: impl Iterator<Item = &'a [u8]>, cap: usize) -> Vec<u8> {
        for p in pixels {
            let a = &mut self.acc[cell_key(p)];
            if a[0] == 0 {
                self.occupied.push(cell_key(p) as u32);
            }
            a[0] += 1;
            a[1] += u32::from(p[0]);
            a[2] += u32::from(p[1]);
            a[3] += u32::from(p[2]);
        }
        let mut cells: Vec<Cell> = Vec::with_capacity(self.occupied.len());
        for &k in &self.occupied {
            let a = &mut self.acc[k as usize];
            let n = a[0] as f32;
            cells.push(Cell { key: k, n: a[0], mean: [a[1] as f32 / n, a[2] as f32 / n, a[3] as f32 / n] });
            *a = [0; 4];
        }
        self.occupied.clear();

        let (cost, axis) = box_stats(&cells, 0, cells.len());
        let mut boxes = vec![CutBox { lo: 0, hi: cells.len(), cost, axis }];
        while boxes.len() < cap {
            let Some((bi, _)) = boxes.iter().enumerate().filter(|(_, b)| b.hi - b.lo > 1).max_by(|a, b| a.1.cost.total_cmp(&b.1.cost)) else { break };
            let CutBox { lo, hi, axis, .. } = boxes[bi];
            cells[lo..hi].sort_unstable_by(|a, b| a.mean[axis].total_cmp(&b.mean[axis]));
            let total: u64 = cells[lo..hi].iter().map(|c| u64::from(c.n)).sum();
            let (mut run, mut mid) = (0u64, lo + 1);
            for (i, c) in cells[lo..hi - 1].iter().enumerate() {
                run += u64::from(c.n);
                mid = lo + i + 1;
                if run * 2 >= total {
                    break;
                }
            }
            let (c1, a1) = box_stats(&cells, lo, mid);
            let (c2, a2) = box_stats(&cells, mid, hi);
            boxes[bi] = CutBox { lo, hi: mid, cost: c1, axis: a1 };
            boxes.push(CutBox { lo: mid, hi, cost: c2, axis: a2 });
        }

        let mut palette = Vec::with_capacity(boxes.len() * 3);
        for (i, b) in boxes.iter().enumerate() {
            let (mut n, mut m) = (0f64, [0f64; 3]);
            for c in &cells[b.lo..b.hi] {
                n += f64::from(c.n);
                for (mk, &v) in m.iter_mut().zip(&c.mean) {
                    *mk += f64::from(c.n) * f64::from(v);
                }
                self.slot[c.key as usize] = i as u8;
            }
            palette.extend(m.iter().map(|v| (v / n).round().clamp(0.0, 255.0) as u8));
        }
        palette
    }
}

pub struct GifWriter {
    enc: Encoder<Vec<u8>>,
    width: usize,
    height: usize,
    delay_cs: u16,
    prev: Option<Vec<u8>>,
    quant: Option<Quantizer>,
}

impl GifWriter {
    /// `looping`: write the NETSCAPE loop-forever extension; otherwise the GIF plays once.
    pub fn new(width: u32, height: u32, delay_cs: u16, looping: bool) -> Result<Self, String> {
        let mut enc = Encoder::new(Vec::new(), width as u16, height as u16, &[]).map_err(|e| e.to_string())?;
        if looping {
            enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        }
        Ok(GifWriter { enc, width: width as usize, height: height as usize, delay_cs, prev: None, quant: None })
    }

    /// Appends a frame given as opaque RGB (`width * height * 3` bytes).
    pub fn push(&mut self, rgb: Vec<u8>) -> Result<(), String> {
        debug_assert_eq!(rgb.len(), self.width * self.height * 3);
        let (w, h) = (self.width, self.height);

        // Bounding box of changed pixels.
        let (x0, y0, x1, y1) = match &self.prev {
            None => (0, 0, w, h),
            Some(prev) => {
                let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
                for y in 0..h {
                    let a = &rgb[y * w * 3..(y + 1) * w * 3];
                    let b = &prev[y * w * 3..(y + 1) * w * 3];
                    if a == b {
                        continue;
                    }
                    let first = a.chunks_exact(3).zip(b.chunks_exact(3)).position(|(p, q)| p != q).unwrap_or(0);
                    let last = a.chunks_exact(3).zip(b.chunks_exact(3)).rposition(|(p, q)| p != q).unwrap_or(0);
                    x0 = x0.min(first);
                    x1 = x1.max(last + 1);
                    y0 = y0.min(y);
                    y1 = y + 1;
                }
                if x1 <= x0 || y1 <= y0 {
                    // Identical to the previous frame: a 1x1 fully transparent patch keeps the timing.
                    let frame = Frame {
                        delay: self.delay_cs,
                        dispose: DisposalMethod::Keep,
                        transparent: Some(0),
                        width: 1,
                        height: 1,
                        palette: Some(vec![0, 0, 0]),
                        buffer: vec![0u8].into(),
                        ..Frame::default()
                    };
                    self.enc.write_frame(&frame).map_err(|e| e.to_string())?;
                    return Ok(());
                }
                (x0, y0, x1, y1)
            }
        };
        let (bw, bh) = (x1 - x0, y1 - y0);

        // Which pixels in the box must be coded (changed, or everything on the first frame).
        let changed = |x: usize, y: usize| match &self.prev {
            None => true,
            Some(prev) => {
                let o = (y * w + x) * 3;
                rgb[o..o + 3] != prev[o..o + 3]
            }
        };
        let mut mask = Vec::with_capacity(bw * bh);
        let mut n_changed = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let c = changed(x, y);
                n_changed += usize::from(c);
                mask.push(c);
            }
        }
        let has_transparent = n_changed < bw * bh;
        let cap = if has_transparent { 255 } else { 256 };

        // Exact palette when few colors are used.
        let mut exact: PixMap = PixMap::default();
        let mut order: Vec<u32> = Vec::new();
        let mut fits = true;
        'scan: for (k, y) in (y0..y1).enumerate() {
            for (j, x) in (x0..x1).enumerate() {
                if !mask[k * bw + j] {
                    continue;
                }
                let o = (y * w + x) * 3;
                let key = pack(&rgb[o..o + 3]);
                if let std::collections::hash_map::Entry::Vacant(e) = exact.entry(key) {
                    if order.len() == cap {
                        fits = false;
                        break 'scan;
                    }
                    e.insert(order.len() as u8);
                    order.push(key);
                }
            }
        }

        let mut idx = vec![0u8; bw * bh];
        let mut palette: Vec<u8>;
        let transparent: Option<u8>;
        if fits {
            palette = order.iter().flat_map(|&k| [(k >> 16) as u8, (k >> 8) as u8, k as u8]).collect();
            let t = order.len() as u8; // only used when has_transparent (then order.len() <= 255)
            transparent = has_transparent.then_some(t);
            for (k, y) in (y0..y1).enumerate() {
                for (j, x) in (x0..x1).enumerate() {
                    idx[k * bw + j] = if mask[k * bw + j] {
                        let o = (y * w + x) * 3;
                        exact[&pack(&rgb[o..o + 3])]
                    } else {
                        t
                    };
                }
            }
        } else {
            let quant = self.quant.get_or_insert_with(Quantizer::new);
            let changed_px = (y0..y1).enumerate().flat_map(|(k, y)| {
                let mask = &mask;
                let rgb = &rgb;
                (x0..x1).enumerate().filter(move |(j, _)| mask[k * bw + j]).map(move |(_, x)| &rgb[(y * w + x) * 3..(y * w + x) * 3 + 3])
            });
            palette = quant.build(changed_px, cap);
            let t = (palette.len() / 3) as u8;
            transparent = has_transparent.then_some(t);
            for (k, y) in (y0..y1).enumerate() {
                for (j, x) in (x0..x1).enumerate() {
                    idx[k * bw + j] = if mask[k * bw + j] {
                        let o = (y * w + x) * 3;
                        quant.slot[cell_key(&rgb[o..o + 3])]
                    } else {
                        t
                    };
                }
            }
        }
        if transparent.is_some() {
            palette.extend_from_slice(&[0, 0, 0]);
        }
        if palette.is_empty() {
            palette.extend_from_slice(&[0, 0, 0]);
        }

        let frame = Frame {
            delay: self.delay_cs,
            dispose: DisposalMethod::Keep,
            transparent,
            left: x0 as u16,
            top: y0 as u16,
            width: bw as u16,
            height: bh as u16,
            palette: Some(palette),
            buffer: idx.into(),
            ..Frame::default()
        };
        self.enc.write_frame(&frame).map_err(|e| e.to_string())?;
        self.prev = Some(rgb);
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        self.enc.into_inner().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, c: [u8; 3]) -> Vec<u8> {
        c.iter().copied().cycle().take(w * h * 3).collect()
    }

    fn decode(bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts.read_info(bytes).unwrap();
        let (w, h) = (dec.width() as usize, dec.height() as usize);
        let mut canvas = vec![0u8; w * h * 4];
        let mut out = Vec::new();
        while let Some(f) = dec.read_next_frame().unwrap() {
            for y in 0..f.height as usize {
                for x in 0..f.width as usize {
                    let s = (y * f.width as usize + x) * 4;
                    if f.buffer[s + 3] != 0 {
                        let d = ((y + f.top as usize) * w + x + f.left as usize) * 4;
                        canvas[d..d + 4].copy_from_slice(&f.buffer[s..s + 4]);
                    }
                }
            }
            out.push(canvas.clone());
        }
        out
    }

    #[test]
    fn delta_frames_roundtrip() {
        let (w, h) = (20, 10);
        let a = solid(w, h, [255, 255, 255]);
        let mut b = a.clone();
        for x in 5..8 {
            let o = (3 * w + x) * 3;
            b[o..o + 3].copy_from_slice(&[255, 0, 0]);
        }
        let mut g = GifWriter::new(w as u32, h as u32, 8, true).unwrap();
        g.push(a.clone()).unwrap();
        g.push(b.clone()).unwrap();
        g.push(b.clone()).unwrap(); // identical -> 1x1 transparent patch
        let bytes = g.finish().unwrap();
        assert_eq!(&bytes[..6], b"GIF89a");
        let frames = decode(&bytes);
        assert_eq!(frames.len(), 3);
        for (got, want) in frames.iter().zip([&a, &b, &b]) {
            let rgb: Vec<u8> = got.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            assert_eq!(&rgb, want);
        }
    }

    #[test]
    fn many_colors_use_quantiser() {
        let (w, h) = (64, 64);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 4) as u8, ((i * 7) % 256) as u8]).collect();
        let mut g = GifWriter::new(w as u32, h as u32, 5, false).unwrap();
        g.push(rgb.clone()).unwrap();
        let bytes = g.finish().unwrap();
        let f = &decode(&bytes)[0];
        let mut err = 0u64;
        for (p, q) in f.chunks_exact(4).zip(rgb.chunks_exact(3)) {
            err += (0..3).map(|c| (i32::from(p[c]) - i32::from(q[c])).unsigned_abs() as u64).sum::<u64>();
        }
        assert!(err / (w * h) as u64 / 3 < 24, "mean abs error too high: {}", err / (w * h) as u64 / 3);
        // No NETSCAPE loop extension when not looping.
        assert!(!bytes.windows(11).any(|w| w == b"NETSCAPE2.0"));
    }
}
