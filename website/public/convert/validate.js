// Port of the page-local cache validator in tools/font_prepare/prepare_book.py.
// Input: Map of file name -> Uint8Array for one /FCACHE/<BOOKID>/ folder.

const MAX_PAGE_BYTES = 24 * 1024;
const MAX_FONT_BYTES = 24 * 1024;
const MAX_PAGE_GLYPHS = 1024;
const VFNT_HEADER_LEN = 44, VFNT_METRICS_LEN = 16, VFNT_BITMAP_INDEX_LEN = 16;
const VRUN_HEADER_LEN = 20, VRUN_RECORD_LEN = 20;
import { SCRIPTS, byId } from "../assets/scripts.js";

const MAX_PAGE_FONTS = 3;

const ascii = (b, s, e) => String.fromCharCode(...b.subarray(s, e));
function dv(b) { return new DataView(b.buffer, b.byteOffset, b.byteLength); }
function checkedRange(total, start, length, label) {
  if (start < 0 || length < 0 || start + length > total) throw new Error(`${label} range outside asset`);
}
export function base36(value, digits = 5) {
  return value.toString(36).toUpperCase().padStart(digits, "0");
}
export const isFat83 = (name) => /^[A-Za-z0-9_]{1,8}(\.[A-Za-z0-9_]{1,3})?$/.test(name);

function validateVfnt(name, data) {
  if (data.length > MAX_FONT_BYTES) throw new Error(`${name} is ${data.length} bytes; firmware font limit is ${MAX_FONT_BYTES}`);
  if (data.length < VFNT_HEADER_LEN || ascii(data, 0, 4) !== "VFNT") throw new Error(`${name} has invalid VFNT header`);
  const v = dv(data);
  if (v.getUint16(4, true) !== 1 || v.getUint16(42, true) !== 1) throw new Error(`${name} has unsupported VFNT version or bitmap format`);
  const count = v.getUint32(20, true), metrics = v.getUint32(24, true), index = v.getUint32(28, true);
  const bitmapOffset = v.getUint32(32, true), bitmapLen = v.getUint32(36, true);
  checkedRange(data.length, metrics, count * VFNT_METRICS_LEN, `${name} metrics`);
  checkedRange(data.length, index, count * VFNT_BITMAP_INDEX_LEN, `${name} bitmap index`);
  checkedRange(data.length, bitmapOffset, bitmapLen, `${name} bitmap data`);
  const ids = new Set();
  for (let i = 0; i < count; i++) {
    const m = metrics + i * VFNT_METRICS_LEN, b = index + i * VFNT_BITMAP_INDEX_LEN;
    const id = v.getUint32(m, true);
    if (v.getUint32(b, true) !== id) throw new Error(`${name} metrics/bitmap glyph mismatch`);
    checkedRange(bitmapLen, v.getUint32(b + 4, true), v.getUint32(b + 8, true), `${name} glyph`);
    ids.add(id);
  }
  if (!ids.size) throw new Error(`${name} contains no glyphs`);
  return ids;
}

function validateVrun(name, data) {
  if (data.length > MAX_PAGE_BYTES) throw new Error(`${name} is ${data.length} bytes; firmware page limit is ${MAX_PAGE_BYTES}`);
  if (data.length < VRUN_HEADER_LEN || ascii(data, 0, 4) !== "VRUN") throw new Error(`${name} has invalid VRUN header`);
  const v = dv(data);
  if (v.getUint16(4, true) !== 1 || v.getUint16(6, true) < VRUN_HEADER_LEN) throw new Error(`${name} has unsupported VRUN version`);
  const count = v.getUint32(8, true);
  if (count > MAX_PAGE_GLYPHS) throw new Error(`${name} has ${count} glyphs; firmware limit is ${MAX_PAGE_GLYPHS}`);
  checkedRange(data.length, VRUN_HEADER_LEN, count * VRUN_RECORD_LEN, `${name} records`);
  const refs = [];
  for (let i = 0; i < count; i++) {
    const o = VRUN_HEADER_LEN + i * VRUN_RECORD_LEN;
    refs.push([v.getUint32(o, true), v.getUint32(o + 4, true)]);
  }
  return refs;
}

function sourceMatches(cacheSource, devicePath) {
  const strip = (s) => s.trim().replace(/^[\/\\]+/, "");
  const base = (s) => s.split(/[\/\\]/).pop();
  const a = strip(cacheSource), b = strip(devicePath);
  return a.toLowerCase() === b.toLowerCase() || base(a).toLowerCase() === base(b).toLowerCase();
}

/** Returns the OK lines the CLI validator prints. Throws on the first problem. */
export function validateCache(files, devicePath) {
  for (const name of files.keys()) if (!isFat83(name)) throw new Error(`cache filename is not FAT 8.3-safe: ${name}`);
  const metaBytes = files.get("META.TXT");
  if (!metaBytes) throw new Error("missing META.TXT");
  const meta = {};
  for (const raw of new TextDecoder().decode(metaBytes).split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || !line.includes("=")) continue;
    const k = line.indexOf("=");
    meta[line.slice(0, k).trim()] = line.slice(k + 1).trim();
  }
  if (devicePath && meta.source && !sourceMatches(meta.source, devicePath)) throw new Error(`META source=${meta.source} does not match device path=${devicePath}`);
  if (Number(meta.cache_format) !== 2) throw new Error(`unsupported cache_format=${meta.cache_format}`);
  const pageCount = Number(meta.page_count || 0);
  if (!(pageCount > 0 && pageCount <= 36 ** 5)) throw new Error(`invalid page_count=${pageCount}`);
  let largestPage = ["", 0], largestFont = ["", 0];
  const scriptPages = Object.fromEntries(SCRIPTS.map((s) => [s.name, 0]));
  for (let page = 0; page < pageCount; page++) {
    const pageName = `P${base36(page)}.VRN`;
    const data = files.get(pageName);
    if (!data) throw new Error(`missing page asset: ${pageName}`);
    const refs = validateVrun(pageName, data);
    if (data.length > largestPage[1]) largestPage = [pageName, data.length];
    const byFont = new Map();
    for (const [font, glyph] of refs) {
      if (!byId.has(font)) throw new Error(`${pageName} references unknown font slot ${font}`);
      if (!byFont.has(font)) byFont.set(font, new Set());
      byFont.get(font).add(glyph);
    }
    if (byFont.size > MAX_PAGE_FONTS) throw new Error(`${pageName} needs ${byFont.size} fonts; the X4 Reader loads at most ${MAX_PAGE_FONTS}`);
    for (const [font, glyphs] of byFont) {
      const fontName = `${byId.get(font).prefix}${base36(page)}.VFN`;
      const fdata = files.get(fontName);
      if (!fdata) throw new Error(`${pageName} requires missing page font: ${fontName}`);
      const available = validateVfnt(fontName, fdata);
      let missing = 0;
      for (const g of glyphs) if (!available.has(g)) missing++;
      if (missing) throw new Error(`${pageName} references ${missing} glyph(s) absent from ${fontName}`);
      scriptPages[byId.get(font).name]++;
      if (fdata.length > largestFont[1]) largestFont = [fontName, fdata.length];
    }
  }
  return [
    `OK: page-local cache format=2 pages=${pageCount}`,
    `OK: largest page asset=${largestPage[0]} bytes=${largestPage[1]}`,
    `OK: largest page font=${largestFont[0]} bytes=${largestFont[1]}`,
    "OK: script pages " + SCRIPTS.filter((s) => s.id <= 3 || scriptPages[s.name]).map((s) => `${s.name.replace(" ", "")}=${scriptPages[s.name]}`).join(" "),
  ];
}
