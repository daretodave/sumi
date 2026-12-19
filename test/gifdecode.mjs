// Minimal GIF89a decoder for tests: walks the blocks, LZW-decodes every frame and composites
// them onto a canvas (disposal "keep" only, which is all Sumi emits).

function lzw(minCode, data, n) {
  const clear = 1 << minCode, eoi = clear + 1;
  const out = new Uint8Array(n);
  let o = 0, size = minCode + 1, next = eoi + 1, prev = -1, bits = 0, acc = 0, p = 0;
  const pre = new Int32Array(4096), suf = new Uint8Array(4096), len = new Int32Array(4096);
  for (let i = 0; i < clear; i++) { suf[i] = i; len[i] = 1; pre[i] = -1; }
  const emit = (code) => {
    const l = len[code];
    let c = code;
    for (let k = l - 1; k >= 0; k--) { if (o + k < n) out[o + k] = suf[c]; c = pre[c]; }
    o += l;
  };
  const first = (code) => { let c = code; while (pre[c] !== -1) c = pre[c]; return suf[c]; };
  while (o < n) {
    while (bits < size) { if (p >= data.length) return out; acc |= data[p++] << bits; bits += 8; }
    const code = acc & ((1 << size) - 1);
    acc >>>= size; bits -= size;
    if (code === clear) { size = minCode + 1; next = eoi + 1; prev = -1; continue; }
    if (code === eoi) break;
    if (prev === -1) { emit(code); prev = code; continue; }
    if (code < next) {
      emit(code);
      if (next < 4096) { pre[next] = prev; suf[next] = first(code); len[next] = len[prev] + 1; next++; }
    } else {
      if (next < 4096) { pre[next] = prev; suf[next] = first(prev); len[next] = len[prev] + 1; next++; }
      emit(next - 1);
    }
    prev = code;
    if (next === (1 << size) && size < 12) size++;
  }
  return out;
}

/** @returns {{width, height, loop: boolean, delays: number[], frames: Buffer[] (RGBA canvas after each frame), rects: object[]}} */
export function decodeGif(buf) {
  const sig = buf.subarray(0, 6).toString('latin1');
  if (sig !== 'GIF89a' && sig !== 'GIF87a') throw new Error('not a GIF: ' + sig);
  const width = buf.readUInt16LE(6), height = buf.readUInt16LE(8);
  const flags = buf[10];
  let p = 13;
  let gct = null;
  if (flags & 0x80) { const sz = 3 * (1 << ((flags & 7) + 1)); gct = buf.subarray(p, p + sz); p += sz; }
  const res = { width, height, loop: false, delays: [], frames: [], rects: [] };
  const canvas = Buffer.alloc(width * height * 4);
  let gce = { delay: 0, transparent: -1 };
  for (;;) {
    const b = buf[p++];
    if (b === 0x3b) break;
    if (b === 0x21) {
      const label = buf[p++];
      if (label === 0xf9) {
        gce = { delay: buf.readUInt16LE(p + 2), transparent: buf[p + 1] & 1 ? buf[p + 4] : -1 };
      } else if (label === 0xff && buf.subarray(p + 1, p + 12).toString('latin1') === 'NETSCAPE2.0') {
        res.loop = true;
      }
      for (let sz = buf[p]; sz !== 0; sz = buf[p]) p += sz + 1;
      p++;
    } else if (b === 0x2c) {
      const x = buf.readUInt16LE(p), y = buf.readUInt16LE(p + 2), w = buf.readUInt16LE(p + 4), h = buf.readUInt16LE(p + 6);
      const f = buf[p + 8];
      p += 9;
      let ct = gct;
      if (f & 0x80) { const sz = 3 * (1 << ((f & 7) + 1)); ct = buf.subarray(p, p + sz); p += sz; }
      const minCode = buf[p++];
      const chunks = [];
      for (let sz = buf[p]; sz !== 0; sz = buf[p]) { chunks.push(buf.subarray(p + 1, p + 1 + sz)); p += sz + 1; }
      p++;
      const idx = lzw(minCode, Buffer.concat(chunks), w * h);
      for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
        const c = idx[j * w + i];
        if (c === gce.transparent) continue;
        const d = ((y + j) * width + x + i) * 4;
        canvas[d] = ct[c * 3]; canvas[d + 1] = ct[c * 3 + 1]; canvas[d + 2] = ct[c * 3 + 2]; canvas[d + 3] = 255;
      }
      res.frames.push(Buffer.from(canvas));
      res.delays.push(gce.delay);
      res.rects.push({ x, y, w, h });
      gce = { delay: 0, transparent: -1 };
    } else throw new Error('bad block 0x' + b.toString(16) + ' at ' + (p - 1));
  }
  return res;
}
