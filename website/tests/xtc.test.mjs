// Unit tests for the Sticky XTC output. Run: node --test website/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { XTC_WIDTH, XTC_HEIGHT, parseVfnt, renderPage, buildXtc, readXtc, xtcFileName } from "../public/convert/xtc.js";

const blank = () => new Uint8Array((XTC_WIDTH / 8) * XTC_HEIGHT).fill(0xff);

// A one-glyph VFNT: 8x2 glyph id 7, rows 0b10000001 and 0b11111111.
function tinyVfnt() {
  const b = new Uint8Array(68 + 2);
  const v = new DataView(b.buffer);
  v.setUint32(20, 1, true); // glyph count
  v.setUint32(24, 36, true); // metrics table
  v.setUint32(28, 52, true); // index table
  v.setUint32(32, 68, true); // bitmap data
  v.setUint32(36, 7, true); // glyph id
  v.setUint16(48, 8, true); // width
  v.setUint16(50, 2, true); // height
  v.setUint32(56, 0, true); // bitmap offset
  v.setUint16(52 + 12, 1, true); // stride
  b[68] = 0b10000001;
  b[69] = 0b11111111;
  return b;
}

// A one-run VRUN: font 1, glyph 7, at (3, 5).
function tinyVrun() {
  const b = new Uint8Array(40);
  const v = new DataView(b.buffer);
  v.setUint32(8, 1, true);
  v.setUint16(12, 100, true);
  v.setUint16(14, 100, true);
  v.setUint32(20, 1, true);
  v.setUint32(24, 7, true);
  v.setInt16(28, 3, true);
  v.setInt16(30, 5, true);
  return b;
}

const black = (page, x, y) => !(page[y * (XTC_WIDTH / 8) + (x >> 3)] & (0x80 >> (x & 7)));

test("a run draws its glyph at the page offset, 0 = black", () => {
  const font = tinyVfnt();
  const page = renderPage(tinyVrun(), { 1: { data: font, glyphs: parseVfnt(font) } }, 16, 24);
  assert.ok(black(page, 19, 29), "top-left pixel");
  assert.ok(!black(page, 20, 29), "gap in the first row");
  assert.ok(black(page, 26, 29), "top-right pixel");
  for (let x = 19; x < 27; x++) assert.ok(black(page, x, 30), `second row x=${x}`);
  assert.ok(!black(page, 0, 0));
});

test("runs off the page and unknown glyphs are skipped", () => {
  const font = tinyVfnt();
  const page = renderPage(tinyVrun(), { 1: { data: font, glyphs: parseVfnt(font) } }, XTC_WIDTH, XTC_HEIGHT);
  assert.deepEqual(page, blank());
  assert.deepEqual(renderPage(tinyVrun(), {}, 0, 0), blank());
});

test("an XTC reads back with its header, metadata, chapters and pages", () => {
  const p1 = blank(); p1[0] = 0x7f;
  const p2 = blank(); p2[p2.length - 1] = 0xfe;
  const p3 = blank();
  const xtc = buildXtc({ title: "रामायण", author: "वाल्मीकि", pages: [p1, p2, p3], chapters: [{ name: "बालकाण्ड", start: 0 }, { name: "अयोध्याकाण्ड", start: 2 }] });
  const v = new DataView(xtc.buffer);
  assert.equal(v.getUint32(0, true), 0x00435458);
  assert.equal(v.getBigUint64(16, true), 56n, "metadata right after the 56-byte header");
  assert.equal(v.getUint32(48, true), 56 + 192, "chapters after the metadata");
  const back = readXtc(xtc);
  assert.deepEqual(back.version, [1, 0]);
  assert.equal(back.pageCount, 3);
  assert.equal(back.title, "रामायण");
  assert.equal(back.author, "वाल्मीकि");
  assert.deepEqual(back.chapters, [{ name: "बालकाण्ड", start: 0, end: 1 }, { name: "अयोध्याकाण्ड", start: 2, end: 2 }]);
  assert.equal(back.pages[0].width, 480);
  assert.equal(back.pages[0].height, 800);
  assert.deepEqual(back.pages[0].bits, p1);
  assert.deepEqual(back.pages[1].bits, p2);
});

test("long titles are cut on a character boundary and stay NUL-terminated", () => {
  const xtc = buildXtc({ title: "अ".repeat(100), pages: [blank()] });
  const back = readXtc(xtc);
  assert.ok(new TextEncoder().encode(back.title).length <= 127);
  assert.ok(/^अ+$/.test(back.title));
  assert.equal(xtc[56 + 127], 0);
});

test("a book without chapters has the chapter flag off", () => {
  const xtc = buildXtc({ title: "T", pages: [blank()] });
  assert.equal(xtc[11], 0);
  assert.deepEqual(readXtc(xtc).chapters, []);
  assert.throws(() => buildXtc({ title: "T", pages: [] }));
});

test("file names drop characters FAT cannot hold", () => {
  assert.equal(xtcFileName('A: "B"/C?'), "A B C.xtc");
  assert.equal(xtcFileName(""), "book.xtc");
});
