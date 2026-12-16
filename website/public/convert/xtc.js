// XTC output for the reTerminal Sticky (Vaachak for the Sticky).
//
// The Sticky renders EPUB itself but cannot shape Indic scripts, while its
// reader opens XTC: a container of pre-rendered 1-bit pages. So the same
// engine that prepares X4 books shapes and lays out the pages here, and
// each page is drawn from its VRUN glyph runs and VFNT bitmaps into a
// 480 × 800 XTG page.
//
// XTC layout written here (all little-endian):
//   header       56 bytes  magic "XTC\0", version 1.0, page count, flags,
//                          metadata / page-table / data / chapter offsets
//   metadata    192 bytes  title (128, NUL-padded UTF-8), author (64)
//   chapters  96 × n       name (80, NUL-padded UTF-8), start, end (1-based u16)
//   page table 16 × pages  data offset (u64), size (u32), width, height (u16)
//   pages                  XTG: 22-byte header, then rows MSB first, 0 = black

export const XTC_WIDTH = 480;
export const XTC_HEIGHT = 800;
const HEADER = 56;
const META = 192;
const CHAPTER = 96;
const PAGE_ENTRY = 16;
const XTG_HEADER = 22;
const ROW_BYTES = XTC_WIDTH / 8;
const PAGE_BYTES = ROW_BYTES * XTC_HEIGHT;

/** Glyph index of a page-local VFNT font: glyph id -> bitmap location. */
export function parseVfnt(data) {
  const v = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const count = v.getUint32(20, true), metrics = v.getUint32(24, true), index = v.getUint32(28, true), bits = v.getUint32(32, true);
  const glyphs = new Map();
  for (let i = 0; i < count; i++) {
    const m = metrics + i * 16, b = index + i * 16;
    glyphs.set(v.getUint32(m, true), { w: v.getUint16(m + 12, true), h: v.getUint16(m + 14, true), off: bits + v.getUint32(b + 4, true), stride: v.getUint16(b + 12, true) });
  }
  return glyphs;
}

/**
 * Draws one VRUN page into a fresh XTG bitmap (480 × 800, 1 = white).
 * fonts maps a script id to { data, glyphs }; the page is placed at
 * (left, top) so the reader's margins stay clear.
 */
export function renderPage(vrun, fonts, left, top) {
  const out = new Uint8Array(PAGE_BYTES).fill(0xff);
  const v = new DataView(vrun.buffer, vrun.byteOffset, vrun.byteLength);
  const count = v.getUint32(8, true);
  for (let i = 0; i < count; i++) {
    const o = 20 + i * 20;
    const font = fonts[v.getUint32(o, true)];
    const g = font && font.glyphs.get(v.getUint32(o + 4, true));
    if (!g) continue;
    const x0 = left + v.getInt16(o + 8, true), y0 = top + v.getInt16(o + 10, true);
    for (let y = 0; y < g.h; y++) {
      const py = y0 + y;
      if (py < 0 || py >= XTC_HEIGHT) continue;
      const row = font.data.subarray(g.off + y * g.stride);
      for (let x = 0; x < g.w; x++) {
        if (!(row[x >> 3] & (0x80 >> (x & 7)))) continue;
        const px = x0 + x;
        if (px < 0 || px >= XTC_WIDTH) continue;
        out[py * ROW_BYTES + (px >> 3)] &= ~(0x80 >> (px & 7));
      }
    }
  }
  return out;
}

function putText(bytes, offset, size, text) {
  // NUL-padded UTF-8, cut on a character boundary so the last byte is NUL.
  const enc = new TextEncoder();
  let s = String(text || "");
  let b = enc.encode(s);
  while (b.length > size - 1) {
    s = s.slice(0, -1);
    b = enc.encode(s);
  }
  bytes.set(b, offset);
}

/**
 * Builds an XTC file.
 * pages: Uint8Array bitmaps from renderPage (480 × 800, 1 = white).
 * chapters: [{ name, start }] with 0-based start pages, in order.
 */
export function buildXtc({ title, author = "", pages, chapters = [] }) {
  if (!pages.length) throw new Error("The book has no pages.");
  if (pages.length > 0xffff) throw new Error("XTC holds at most 65,535 pages.");
  const chapterCount = chapters.length;
  const metaOffset = HEADER;
  const chapterOffset = metaOffset + META;
  const tableOffset = chapterOffset + chapterCount * CHAPTER;
  const dataOffset = tableOffset + pages.length * PAGE_ENTRY;
  const pageSize = XTG_HEADER + PAGE_BYTES;
  const total = dataOffset + pages.length * pageSize;
  const bytes = new Uint8Array(total);
  const v = new DataView(bytes.buffer);

  v.setUint32(0, 0x00435458, true); // "XTC\0"
  v.setUint8(4, 1); // version 1.0
  v.setUint8(5, 0);
  v.setUint16(6, pages.length, true);
  v.setUint8(8, 0); // left to right
  v.setUint8(9, 1); // has metadata
  v.setUint8(10, 0); // no thumbnails
  v.setUint8(11, chapterCount ? 1 : 0);
  v.setUint32(12, 1, true); // current page (1-based)
  v.setBigUint64(16, BigInt(metaOffset), true);
  v.setBigUint64(24, BigInt(tableOffset), true);
  v.setBigUint64(32, BigInt(dataOffset), true);
  v.setBigUint64(40, 0n, true);
  v.setUint32(48, chapterCount ? chapterOffset : 0, true);
  v.setUint32(52, 0, true);

  putText(bytes, metaOffset, 128, title);
  putText(bytes, metaOffset + 128, 64, author);

  chapters.forEach((c, i) => {
    const o = chapterOffset + i * CHAPTER;
    const end = i + 1 < chapterCount ? chapters[i + 1].start : pages.length;
    putText(bytes, o, 80, c.name);
    v.setUint16(o + 0x50, c.start + 1, true);
    v.setUint16(o + 0x52, Math.max(c.start + 1, end), true);
  });

  pages.forEach((page, i) => {
    if (page.length !== PAGE_BYTES) throw new Error(`Page ${i + 1} is not 480 × 800.`);
    const at = dataOffset + i * pageSize;
    const e = tableOffset + i * PAGE_ENTRY;
    v.setBigUint64(e, BigInt(at), true);
    v.setUint32(e + 8, pageSize, true);
    v.setUint16(e + 12, XTC_WIDTH, true);
    v.setUint16(e + 14, XTC_HEIGHT, true);
    v.setUint32(at, 0x00475458, true); // "XTG\0"
    v.setUint16(at + 4, XTC_WIDTH, true);
    v.setUint16(at + 6, XTC_HEIGHT, true);
    v.setUint8(at + 8, 0); // monochrome
    v.setUint8(at + 9, 0); // uncompressed
    v.setUint32(at + 10, PAGE_BYTES, true);
    bytes.set(page, at + XTG_HEADER);
  });
  return bytes;
}

/** Reads an XTC back: header fields, title, author, chapters and page bitmaps. */
export function readXtc(bytes) {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (v.getUint32(0, true) !== 0x00435458) throw new Error("Not an XTC file.");
  const dec = new TextDecoder();
  const str = (o, n) => dec.decode(bytes.subarray(o, o + n)).replace(/\0.*$/s, "");
  const pageCount = v.getUint16(6, true);
  const meta = Number(v.getBigUint64(16, true));
  const table = Number(v.getBigUint64(24, true));
  const chapterOffset = v.getUint32(48, true);
  const chapters = [];
  if (v.getUint8(11) === 1 && chapterOffset) {
    for (let o = chapterOffset; o + CHAPTER <= table; o += CHAPTER) {
      chapters.push({ name: str(o, 80), start: v.getUint16(o + 0x50, true) - 1, end: v.getUint16(o + 0x52, true) - 1 });
    }
  }
  const pages = [];
  for (let i = 0; i < pageCount; i++) {
    const e = table + i * PAGE_ENTRY;
    const at = Number(v.getBigUint64(e, true));
    if (v.getUint32(at, true) !== 0x00475458) throw new Error(`Page ${i + 1} is not an XTG page.`);
    pages.push({ width: v.getUint16(e + 12, true), height: v.getUint16(e + 14, true), bits: bytes.subarray(at + XTG_HEADER, at + XTG_HEADER + v.getUint32(at + 10, true)) });
  }
  return { version: [v.getUint8(4), v.getUint8(5)], pageCount, title: str(meta, 128), author: str(meta + 128, 64), chapters, pages };
}

/** "Title.xtc" with characters FAT and phones dislike replaced. */
export function xtcFileName(title) {
  const stem = String(title || "book").replace(/[\\/:*?"<>|\u0000-\u001f]+/g, " ").replace(/\s+/g, " ").trim().slice(0, 80) || "book";
  return `${stem}.xtc`;
}
