//! Image decoding for `data:` URIs (PNG/JPEG/WebP/GIF) and helpers to turn them into tiny-skia pixmaps.

use tiny_skia::Pixmap;

/// Straight-alpha RGBA8 image.
pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

fn b64_val(c: u8) -> Option<u8> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    })
}

/// Lenient base64 decoder (standard + url-safe alphabets, whitespace and padding ignored).
pub fn base64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in s.as_bytes() {
        let Some(v) = b64_val(c) else { continue };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// Returns the raw bytes and mime of a `data:` URI.
pub fn data_uri_bytes(src: &str) -> Option<(String, Vec<u8>)> {
    let rest = src.trim().strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let is_b64 = meta.to_ascii_lowercase().ends_with(";base64");
    let mime = meta.split(';').next().unwrap_or("").to_ascii_lowercase();
    let bytes = if is_b64 { base64_decode(payload) } else { percent_decode(payload) };
    Some((mime, bytes))
}

pub fn decode_data_uri(src: &str) -> Option<Decoded> {
    let (_mime, bytes) = data_uri_bytes(src)?;
    decode_bytes(&bytes)
}

pub fn decode_bytes(bytes: &[u8]) -> Option<Decoded> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    Some(Decoded { w, h, rgba: img.into_raw() })
}

impl Decoded {
    /// Premultiplied pixmap at `target` size (box-filtered downscale when the source is much larger).
    pub fn to_pixmap(&self, target: Option<(u32, u32)>) -> Option<Pixmap> {
        let (mut w, mut h, mut data) = (self.w, self.h, std::borrow::Cow::Borrowed(&self.rgba[..]));
        if let Some((tw, th)) = target {
            let (tw, th) = (tw.max(1), th.max(1));
            if self.w > tw * 2 || self.h > th * 2 {
                let img = image::RgbaImage::from_raw(self.w, self.h, self.rgba.clone())?;
                let resized = image::imageops::resize(&img, tw.min(self.w), th.min(self.h), image::imageops::FilterType::Triangle);
                w = resized.width();
                h = resized.height();
                data = std::borrow::Cow::Owned(resized.into_raw());
            }
        }
        let mut pm = Pixmap::new(w, h)?;
        for (dst, src) in pm.data_mut().chunks_exact_mut(4).zip(data.chunks_exact(4)) {
            let a = src[3] as u32;
            dst[0] = ((src[0] as u32 * a + 127) / 255) as u8;
            dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
            dst[2] = ((src[2] as u32 * a + 127) / 255) as u8;
            dst[3] = src[3];
        }
        Some(pm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode("aGVsbG8="), b"hello");
        assert_eq!(base64_decode("aGVs\nbG8"), b"hello");
        assert_eq!(base64_decode("TWE="), b"Ma");
    }

    #[test]
    fn decodes_png_data_uri() {
        let uri = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
        let d = decode_data_uri(uri).unwrap();
        assert_eq!((d.w, d.h), (1, 1));
        assert!(decode_data_uri("data:image/png;base64,AAAA").is_none());
        assert!(decode_data_uri("https://example.com/a.png").is_none());
    }
}
