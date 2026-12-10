// One-bit image encoders for the X4.
//   Sleep screens: /VAACHAK/SLEEP/SLEEPnn.BMP, 800 x 480, 1 bit, uncompressed, bottom-up rows,
//     palette [black, white]. The portrait 480 x 800 picture is stored turned a quarter turn
//     counterclockwise, as the sample images in examples/sd-card/VAACHAK/SLEEP are.
//   Flashcard pictures: X4B1, 480 x 800 portrait, 60 bytes a row, MSB first, 1 = black.

export const PORTRAIT_W = 480;
export const PORTRAIT_H = 800;

/**
 * Turns RGBA pixels (PORTRAIT_W x PORTRAIT_H) into a 0/1 ink map (1 = black).
 * mode "dither" uses Floyd-Steinberg error diffusion; "threshold" cuts at `level` (0-255).
 * brightness and contrast are -100..100.
 */
export function toInk(rgba, { mode = "dither", level = 128, brightness = 0, contrast = 0 } = {}) {
  const n = PORTRAIT_W * PORTRAIT_H;
  const gray = new Float32Array(n);
  const c = (100 + contrast) / 100;
  const k = c * c;
  for (let i = 0; i < n; i++) {
    const a = rgba[i * 4 + 3] / 255;
    let y = 0.299 * rgba[i * 4] + 0.587 * rgba[i * 4 + 1] + 0.114 * rgba[i * 4 + 2];
    y = y * a + 255 * (1 - a); // transparent areas become white paper
    y = (y - 128) * k + 128 + brightness * 1.28;
    gray[i] = y;
  }
  const ink = new Uint8Array(n);
  if (mode === "threshold") {
    for (let i = 0; i < n; i++) ink[i] = gray[i] < level ? 1 : 0;
    return ink;
  }
  for (let y = 0; y < PORTRAIT_H; y++) {
    for (let x = 0; x < PORTRAIT_W; x++) {
      const i = y * PORTRAIT_W + x;
      const old = gray[i];
      const black = old < 128;
      ink[i] = black ? 1 : 0;
      const err = old - (black ? 0 : 255);
      if (x + 1 < PORTRAIT_W) gray[i + 1] += (err * 7) / 16;
      if (y + 1 < PORTRAIT_H) {
        if (x > 0) gray[i + PORTRAIT_W - 1] += (err * 3) / 16;
        gray[i + PORTRAIT_W] += (err * 5) / 16;
        if (x + 1 < PORTRAIT_W) gray[i + PORTRAIT_W + 1] += err / 16;
      }
    }
  }
  return ink;
}

/** Sleep screen BMP (800 x 480, 1 bpp) from a portrait ink map. */
export function sleepBmp(ink) {
  const W = PORTRAIT_H, H = PORTRAIT_W; // 800 x 480 stored
  const stride = W / 8; // 100, already a multiple of 4
  const dataLen = stride * H;
  const out = new Uint8Array(62 + dataLen);
  const v = new DataView(out.buffer);
  out[0] = 0x42; out[1] = 0x4d;
  v.setUint32(2, out.length, true);
  v.setUint32(10, 62, true);
  v.setUint32(14, 40, true);
  v.setInt32(18, W, true);
  v.setInt32(22, H, true); // positive: bottom-up rows
  v.setUint16(26, 1, true);
  v.setUint16(28, 1, true);
  v.setUint32(34, dataLen, true);
  v.setInt32(38, 3780, true);
  v.setInt32(42, 3780, true);
  v.setUint32(46, 2, true);
  v.setUint32(50, 2, true);
  // palette: index 0 black, index 1 white (BGRA)
  out.set([0, 0, 0, 0, 255, 255, 255, 0], 54);
  // stored pixel (u, v) shows portrait pixel (x, y) with u = y, v = 479 - x.
  for (let row = 0; row < H; row++) {
    const vv = H - 1 - row; // bottom-up
    const x = PORTRAIT_W - 1 - vv;
    const base = 62 + row * stride;
    for (let u = 0; u < W; u++) {
      if (!ink[u * PORTRAIT_W + x]) out[base + (u >> 3)] |= 0x80 >> (u & 7);
    }
  }
  return out;
}

/** Portrait ink map from a sleep BMP made by sleepBmp (or any 800 x 480 1-bpp BMP). */
export function inkFromSleepBmp(bmp) {
  const v = new DataView(bmp.buffer, bmp.byteOffset, bmp.byteLength);
  if (bmp[0] !== 0x42 || bmp[1] !== 0x4d) throw new Error("not a BMP");
  const offset = v.getUint32(10, true);
  const W = v.getInt32(18, true), Hs = v.getInt32(22, true);
  if (W !== 800 || Math.abs(Hs) !== 480 || v.getUint16(28, true) !== 1) throw new Error("not an 800 x 480 one-bit BMP");
  const white = bmp[54 + 4] + bmp[54 + 5] + bmp[54 + 6] > bmp[54] + bmp[55] + bmp[56] ? 1 : 0;
  const ink = new Uint8Array(PORTRAIT_W * PORTRAIT_H);
  for (let row = 0; row < 480; row++) {
    const vv = Hs > 0 ? 479 - row : row;
    const x = PORTRAIT_W - 1 - vv;
    for (let u = 0; u < 800; u++) {
      const bit = (bmp[offset + row * 100 + (u >> 3)] >> (7 - (u & 7))) & 1;
      ink[u * PORTRAIT_W + x] = bit === white ? 0 : 1;
    }
  }
  return ink;
}

/** Flashcard picture (X4B1, 480 x 800) from a portrait ink map. */
export function flashcardX4b(ink) {
  const stride = PORTRAIT_W / 8;
  const out = new Uint8Array(12 + stride * PORTRAIT_H);
  const v = new DataView(out.buffer);
  out.set([0x58, 0x34, 0x42, 0x31]);
  v.setUint16(4, PORTRAIT_W, true);
  v.setUint16(6, PORTRAIT_H, true);
  v.setUint16(8, stride, true);
  v.setUint16(10, 1, true);
  for (let y = 0; y < PORTRAIT_H; y++) {
    for (let x = 0; x < PORTRAIT_W; x++) {
      if (ink[y * PORTRAIT_W + x]) out[12 + y * stride + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  return out;
}
