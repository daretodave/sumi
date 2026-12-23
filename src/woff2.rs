//! WOFF2 decoder (W3C WOFF 2.0): Brotli stream, table directory with known-tag indices, and reconstruction of the
//! transformed `glyf` / `loca` / `hmtx` tables, producing a plain sfnt. Font collections (`ttcf` flavor) are not
//! supported. Written from the specification.

const KNOWN: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT",
    b"EBLC", b"gasp", b"hdmx", b"kern", b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC", b"JSTF", b"MATH",
    b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar", b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar",
    b"gvar", b"hsty", b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat", b"Gloc", b"Feat", b"Sill",
];

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn new(b: &'a [u8]) -> Self {
        Rd { b, p: 0 }
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(((self.u8()? as u16) << 8) | self.u8()? as u16)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(((self.u16()? as u32) << 16) | self.u16()? as u32)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        Some(s)
    }
    fn base128(&mut self) -> Option<u32> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            if i == 0 && b == 0x80 {
                return None;
            }
            if v & 0xFE00_0000 != 0 {
                return None;
            }
            v = (v << 7) | (b & 0x7f) as u32;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    /// 255UInt16.
    fn u255(&mut self) -> Option<u16> {
        let c = self.u8()?;
        Some(match c {
            253 => self.u16()?,
            255 => 253 + self.u8()? as u16,
            254 => 506 + self.u8()? as u16,
            c => c as u16,
        })
    }
}

struct Entry {
    tag: [u8; 4],
    orig: usize,
    /// Length in the decompressed stream.
    stored: usize,
    transformed: bool,
}

/// Decodes a WOFF2 file into an sfnt (TrueType / OpenType) byte vector.
pub fn decode(b: &[u8]) -> Option<Vec<u8>> {
    let mut r = Rd::new(b);
    if r.take(4)? != b"wOF2" {
        return None;
    }
    let flavor = r.u32()?;
    if flavor == 0x7474_6366 {
        return None; // collections unsupported
    }
    r.u32()?; // length
    let n = r.u16()? as usize;
    r.u16()?;
    r.u32()?; // totalSfntSize
    let comp_size = r.u32()? as usize;
    r.take(24)?; // versions, meta and private block locations
    let mut entries = vec![];
    for _ in 0..n {
        let flags = r.u8()?;
        let idx = (flags & 0x3f) as usize;
        let tag: [u8; 4] = if idx == 63 { r.take(4)?.try_into().ok()? } else { **KNOWN.get(idx)? };
        let ver = flags >> 6;
        let orig = r.base128()? as usize;
        let is_glyf_loca = &tag == b"glyf" || &tag == b"loca";
        let transformed = if is_glyf_loca { ver == 0 } else { ver != 0 };
        let stored = if transformed { r.base128()? as usize } else { orig };
        entries.push(Entry { tag, orig, stored, transformed });
    }
    let comp = b.get(r.p..r.p.checked_add(comp_size)?)?;
    let total: usize = entries.iter().map(|e| e.stored).sum();
    let mut data = Vec::with_capacity(total.min(64 << 20));
    {
        use std::io::Read;
        let mut d = brotli_decompressor::Decompressor::new(comp, 4096);
        d.by_ref().take(64 << 20).read_to_end(&mut data).ok()?;
    }
    if data.len() < total {
        return None;
    }
    // Slice every table.
    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![];
    let mut off = 0;
    let mut glyf_i = None;
    let mut loca_i = None;
    let mut hmtx_i = None;
    for e in &entries {
        let raw = &data[off..off + e.stored];
        off += e.stored;
        let i = tables.len();
        match (&e.tag, e.transformed) {
            (b"glyf", true) => glyf_i = Some(i),
            (b"loca", true) => loca_i = Some(i),
            (b"hmtx", true) => hmtx_i = Some(i),
            _ => {}
        }
        if !e.transformed && raw.len() != e.orig {
            return None;
        }
        tables.push((e.tag, raw.to_vec()));
    }
    let mut x_mins: Vec<i16> = vec![];
    if let Some(gi) = glyf_i {
        let (glyf, loca, xm, fmt) = rebuild_glyf(&tables[gi].1)?;
        tables[gi].1 = glyf;
        x_mins = xm;
        match loca_i {
            Some(li) => tables[li].1 = loca,
            None => return None,
        }
        // Keep head.indexToLocFormat in step with the rebuilt loca.
        if let Some(h) = tables.iter_mut().find(|t| &t.0 == b"head") {
            if h.1.len() >= 52 {
                h.1[50..52].copy_from_slice(&fmt.to_be_bytes());
            }
        }
    }
    if let Some(hi) = hmtx_i {
        let find = |t: &[u8; 4]| tables.iter().find(|x| &x.0 == t).map(|x| x.1.as_slice());
        let nh = u16::from_be_bytes(find(b"hhea")?.get(34..36)?.try_into().ok()?) as usize;
        let ng = u16::from_be_bytes(find(b"maxp")?.get(4..6)?.try_into().ok()?) as usize;
        let hm = rebuild_hmtx(&tables[hi].1, nh, ng, &x_mins)?;
        tables[hi].1 = hm;
    }
    // Assemble the sfnt.
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let nt = tables.len();
    let mut out = Vec::new();
    out.extend_from_slice(&flavor.to_be_bytes());
    out.extend_from_slice(&(nt as u16).to_be_bytes());
    let (mut pow, mut log) = (1usize, 0u16);
    while pow * 2 <= nt {
        pow *= 2;
        log += 1;
    }
    out.extend_from_slice(&((pow * 16) as u16).to_be_bytes());
    out.extend_from_slice(&log.to_be_bytes());
    out.extend_from_slice(&((nt * 16 - pow * 16) as u16).to_be_bytes());
    let mut offset = 12 + 16 * nt;
    for (tag, d) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(d).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        offset += (d.len() + 3) & !3;
    }
    for (_, d) in &tables {
        out.extend_from_slice(d);
        out.resize((out.len() + 3) & !3, 0);
    }
    Some(out)
}

fn checksum(d: &[u8]) -> u32 {
    let mut s: u32 = 0;
    for c in d.chunks(4) {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s = s.wrapping_add(u32::from_be_bytes(w));
    }
    s
}

fn rebuild_hmtx(t: &[u8], nh: usize, ng: usize, x_mins: &[i16]) -> Option<Vec<u8>> {
    let mut r = Rd::new(t);
    let flags = r.u8()?;
    let mut adv = vec![];
    for _ in 0..nh {
        adv.push(r.u16()?);
    }
    let lsb_absent = flags & 1 != 0;
    let mono_absent = flags & 2 != 0;
    let mut lsb = vec![];
    for i in 0..nh {
        lsb.push(if lsb_absent { *x_mins.get(i)? } else { r.u16()? as i16 });
    }
    for i in nh..ng {
        lsb.push(if mono_absent { *x_mins.get(i)? } else { r.u16()? as i16 });
    }
    let mut out = Vec::new();
    for i in 0..nh {
        out.extend_from_slice(&adv[i].to_be_bytes());
        out.extend_from_slice(&lsb[i].to_be_bytes());
    }
    for l in lsb.iter().skip(nh) {
        out.extend_from_slice(&l.to_be_bytes());
    }
    Some(out)
}

fn with_sign(flag: u8, v: i32) -> i32 {
    if flag & 1 != 0 { v } else { -v }
}

/// Returns (glyf, loca, xMin per glyph, indexFormat).
fn rebuild_glyf(t: &[u8]) -> Option<(Vec<u8>, Vec<u8>, Vec<i16>, u16)> {
    let mut h = Rd::new(t);
    h.u16()?;
    let opt = h.u16()?;
    let ng = h.u16()? as usize;
    let index_format = h.u16()?;
    let mut sizes = [0usize; 7];
    for s in sizes.iter_mut() {
        *s = h.u32()? as usize;
    }
    let mut pos = h.p;
    let mut streams = vec![];
    for s in sizes {
        streams.push(Rd::new(t.get(pos..pos.checked_add(s)?)?));
        pos += s;
    }
    let overlap = if opt & 1 != 0 { t.get(pos..pos + ng.div_ceil(8)) } else { None };
    let [mut n_contour, mut n_points, mut flag_s, mut glyph_s, mut comp_s, mut bbox_s, mut instr_s]: [Rd; 7] = streams.try_into().ok()?;
    let bitmap_len = 4 * ng.div_ceil(32);
    let bbox_bitmap = bbox_s.take(bitmap_len)?;

    let mut glyf: Vec<u8> = vec![];
    let mut offsets: Vec<u32> = vec![0];
    let mut x_mins = vec![];
    for g in 0..ng {
        let nc = n_contour.u16()? as i16;
        let has_bbox = bbox_bitmap[g >> 3] & (0x80 >> (g & 7)) != 0;
        if nc == 0 {
            x_mins.push(0);
        } else if nc > 0 {
            let nc = nc as usize;
            let mut end_pts = vec![];
            let mut total = 0usize;
            for _ in 0..nc {
                total += n_points.u255()? as usize;
                end_pts.push((total as u16).wrapping_sub(1));
            }
            // Points.
            let mut pts: Vec<(i32, i32, bool)> = Vec::with_capacity(total);
            let (mut x, mut y) = (0i32, 0i32);
            for _ in 0..total {
                let f = flag_s.u8()?;
                let on = f & 0x80 == 0;
                let f = f & 0x7f;
                let (dx, dy) = if f < 10 {
                    let b0 = glyph_s.u8()? as i32;
                    (0, with_sign(f, (((f & 14) as i32) << 7) + b0))
                } else if f < 20 {
                    let b0 = glyph_s.u8()? as i32;
                    (with_sign(f, ((((f - 10) & 14) as i32) << 7) + b0), 0)
                } else if f < 84 {
                    let b0 = (f - 20) as i32;
                    let b1 = glyph_s.u8()? as i32;
                    (with_sign(f, 1 + (b0 & 0x30) + (b1 >> 4)), with_sign(f >> 1, 1 + ((b0 & 0x0c) << 2) + (b1 & 0x0f)))
                } else if f < 120 {
                    let b0 = (f - 84) as i32;
                    let d0 = glyph_s.u8()? as i32;
                    let d1 = glyph_s.u8()? as i32;
                    (with_sign(f, 1 + ((b0 / 12) << 8) + d0), with_sign(f >> 1, 1 + (((b0 % 12) >> 2) << 8) + d1))
                } else if f < 124 {
                    let d0 = glyph_s.u8()? as i32;
                    let d1 = glyph_s.u8()? as i32;
                    let d2 = glyph_s.u8()? as i32;
                    (with_sign(f, (d0 << 4) + (d1 >> 4)), with_sign(f >> 1, ((d1 & 0xf) << 8) + d2))
                } else {
                    let d = glyph_s.take(4)?;
                    (with_sign(f, ((d[0] as i32) << 8) + d[1] as i32), with_sign(f >> 1, ((d[2] as i32) << 8) + d[3] as i32))
                };
                x += dx;
                y += dy;
                pts.push((x, y, on));
            }
            let ilen = glyph_s.u255()? as usize;
            let instr = instr_s.take(ilen)?;
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for p in &pts {
                x0 = x0.min(p.0);
                y0 = y0.min(p.1);
                x1 = x1.max(p.0);
                y1 = y1.max(p.1);
            }
            if pts.is_empty() {
                (x0, y0, x1, y1) = (0, 0, 0, 0);
            }
            let bb = if has_bbox {
                [bbox_s.u16()? as i16, bbox_s.u16()? as i16, bbox_s.u16()? as i16, bbox_s.u16()? as i16]
            } else {
                [x0 as i16, y0 as i16, x1 as i16, y1 as i16]
            };
            x_mins.push(bb[0]);
            glyf.extend_from_slice(&(nc as i16).to_be_bytes());
            for v in bb {
                glyf.extend_from_slice(&v.to_be_bytes());
            }
            for e in &end_pts {
                glyf.extend_from_slice(&e.to_be_bytes());
            }
            glyf.extend_from_slice(&(ilen as u16).to_be_bytes());
            glyf.extend_from_slice(instr);
            let (mut flags, mut xs, mut ys) = (vec![], vec![], vec![]);
            let (mut px, mut py) = (0i32, 0i32);
            let ov = overlap.is_some_and(|o| o.get(g >> 3).is_some_and(|b| b & (1 << (g & 7)) != 0));
            for (i, &(x, y, on)) in pts.iter().enumerate() {
                let mut f = on as u8;
                if i == 0 && ov {
                    f |= 0x40;
                }
                let (dx, dy) = (x - px, y - py);
                (px, py) = (x, y);
                if dx == 0 {
                    f |= 0x10;
                } else if dx.abs() < 256 {
                    f |= 0x02 | if dx > 0 { 0x10 } else { 0 };
                    xs.push(dx.unsigned_abs() as u8);
                } else {
                    xs.extend_from_slice(&(dx as i16).to_be_bytes());
                }
                if dy == 0 {
                    f |= 0x20;
                } else if dy.abs() < 256 {
                    f |= 0x04 | if dy > 0 { 0x20 } else { 0 };
                    ys.push(dy.unsigned_abs() as u8);
                } else {
                    ys.extend_from_slice(&(dy as i16).to_be_bytes());
                }
                flags.push(f);
            }
            glyf.extend_from_slice(&flags);
            glyf.extend_from_slice(&xs);
            glyf.extend_from_slice(&ys);
        } else {
            // Composite: copy the component records, noting whether instructions follow.
            if !has_bbox {
                return None;
            }
            let bb = [bbox_s.u16()?, bbox_s.u16()?, bbox_s.u16()?, bbox_s.u16()?];
            x_mins.push(bb[0] as i16);
            glyf.extend_from_slice(&nc.to_be_bytes());
            for v in bb {
                glyf.extend_from_slice(&v.to_be_bytes());
            }
            let mut have_instr = false;
            loop {
                let flags = comp_s.u16()?;
                let gid = comp_s.u16()?;
                glyf.extend_from_slice(&flags.to_be_bytes());
                glyf.extend_from_slice(&gid.to_be_bytes());
                let mut n = if flags & 1 != 0 { 4 } else { 2 }; // ARG_1_AND_2_ARE_WORDS
                if flags & 0x08 != 0 {
                    n += 2;
                } else if flags & 0x40 != 0 {
                    n += 4;
                } else if flags & 0x80 != 0 {
                    n += 8;
                }
                glyf.extend_from_slice(comp_s.take(n)?);
                have_instr |= flags & 0x100 != 0;
                if flags & 0x20 == 0 {
                    break;
                }
            }
            if have_instr {
                let ilen = glyph_s.u255()? as usize;
                glyf.extend_from_slice(&(ilen as u16).to_be_bytes());
                glyf.extend_from_slice(instr_s.take(ilen)?);
            }
        }
        glyf.resize((glyf.len() + 3) & !3, 0);
        offsets.push(glyf.len() as u32);
    }
    let long = index_format != 0 || glyf.len() > 0x1FFFE;
    let mut loca = Vec::new();
    for o in &offsets {
        if long {
            loca.extend_from_slice(&o.to_be_bytes());
        } else {
            loca.extend_from_slice(&((o / 2) as u16).to_be_bytes());
        }
    }
    Some((glyf, loca, x_mins, long as u16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base128_and_255() {
        assert_eq!(Rd::new(&[0x3f]).base128(), Some(63));
        assert_eq!(Rd::new(&[0x85, 0x07]).base128(), Some(647));
        assert_eq!(Rd::new(&[0x80, 0x01]).base128(), None);
        assert_eq!(Rd::new(&[253, 1, 2]).u255(), Some(258));
        assert_eq!(Rd::new(&[255, 3]).u255(), Some(256));
        assert_eq!(Rd::new(&[254, 3]).u255(), Some(509));
    }

    #[test]
    fn transformed_simple_glyph() {
        // One glyph, a triangle (0,0) (100,0) (0,100), all on-curve, bbox not stored.
        // triplet flags: (100,0): f in 10..20 x-only: f=10+1 -> dx=+(0<<7 | b0); (0,100): f=1 dy=+b0; first (0,0): f=0 -> dy=-0
        let mut t = vec![];
        t.extend_from_slice(&0u16.to_be_bytes());
        t.extend_from_slice(&0u16.to_be_bytes());
        t.extend_from_slice(&1u16.to_be_bytes()); // numGlyphs
        t.extend_from_slice(&1u16.to_be_bytes()); // long loca
        let n_contour = [0u8, 1];
        let n_points = [3u8];
        let flags = [0u8, 11, 1];
        let glyph = [0u8, 100, 100, 0]; // b0 (dy 0), b0 (dx 100), b0 (dy 100), instrLen 0
        let comp: [u8; 0] = [];
        let bbox = [0u8, 0, 0, 0];
        let instr: [u8; 0] = [];
        for s in [n_contour.len(), n_points.len(), flags.len(), glyph.len(), comp.len(), bbox.len(), instr.len()] {
            t.extend_from_slice(&(s as u32).to_be_bytes());
        }
        for s in [&n_contour[..], &n_points, &flags, &glyph, &comp, &bbox, &instr] {
            t.extend_from_slice(s);
        }
        let (glyf, loca, xm, fmt) = rebuild_glyf(&t).unwrap();
        assert_eq!(fmt, 1);
        assert_eq!(xm, vec![0]);
        assert_eq!(loca.len(), 8);
        assert_eq!(i16::from_be_bytes([glyf[0], glyf[1]]), 1);
        assert_eq!(i16::from_be_bytes([glyf[6], glyf[7]]), 100); // xMax
        assert_eq!(i16::from_be_bytes([glyf[8], glyf[9]]), 100); // yMax
    }
}
