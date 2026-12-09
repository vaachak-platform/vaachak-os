// Export decks as topics for the X4 Flashcards app (/VAACHAK/APPS/FLASHCRD).
// Format and limits follow target-xteink-x4/src/vaachak_x4/lua/flashcards_script.rs and apps/home.rs:
//   TOPICS/INDEX.TXT   rows FOLDER|Display Name|TEXT or IMAGE, read up to 2048 bytes
//   TOPICS/<F>/CARDS.TXT  TEXT rows front|back|hint, IMAGE rows IMG|IMG/<8.3>.X4B|IMG/<8.3>.X4B|label,
//                         read up to 8192 bytes; '#' starts a comment anywhere on a line
//   X4B1 images: 12-byte header, 480x800, 1 bit per pixel, MSB first, 1 = black.

export const INDEX_LIMIT = 2048;
export const CARDS_LIMIT = 8192;
const FIELD_LIMIT = 384;      // FlashcardsText<384> for question and answer lines
const HINT_LIMIT = 192 - 6;   // FlashcardsText<192> holds "Hint: " + hint
const W = 480, H = 800, STRIDE = 60;

export const APP_TOM = `id = "FLASHCRD"
name = "Flashcards"
version = "0.2.0"
category = "Productivity"
entry = "MAIN.LUA"
summary = "SD-driven image flashcards with topic folders"

[display]
title = "Flashcards"

[data]
topic_root = "TOPICS"
topic_index = "TOPICS/INDEX.TXT"
card_file = "CARDS.TXT"
image_format = "X4B1"
`;
export const MAIN_LUA = `-- Vaachak Flashcards SD app metadata script
-- Firmware renders image cards from TOPICS/<TOPIC>/CARDS.TXT records.
-- Image row format: IMG|IMG/<CARD>.X4B|IMG/<CARD>.X4B|topic
-- X4B1: 480x800 1bpp, MSB-first, black pixels as 1 bits.
return { id = "FLASHCRD", version = "0.2.0", image_format = "X4B1" }
`;

// Characters the X4 UI body font has (target-xteink-x4/build.rs: ASCII, Latin-1 and the extended list).
const UI_EXTRA = [
  0x0100, 0x0101, 0x0102, 0x0103, 0x0104, 0x0105, 0x0106, 0x0107, 0x010C, 0x010D, 0x010E, 0x010F, 0x0110, 0x0111, 0x0118, 0x0119, 0x011A, 0x011B, 0x011E, 0x011F, 0x0130, 0x0131, 0x0141, 0x0142, 0x0143, 0x0144, 0x0147, 0x0148, 0x0150, 0x0151, 0x0152, 0x0153, 0x0158, 0x0159, 0x015A, 0x015B, 0x015E, 0x015F, 0x0160, 0x0161, 0x0162, 0x0163, 0x0164, 0x0165, 0x016E, 0x016F, 0x0170, 0x0171, 0x0178, 0x0179, 0x017A, 0x017B, 0x017C, 0x017D, 0x017E,
  0x2010, 0x2011, 0x2012, 0x2013, 0x2014, 0x2015, 0x2018, 0x2019, 0x201A, 0x201B, 0x201C, 0x201D, 0x201E, 0x201F, 0x2022, 0x2026, 0x2032, 0x2033, 0x2039, 0x203A,
  0x20AC, 0x20A3, 0x20A4, 0x20A7, 0x20A9, 0x20B9, 0x20BD, 0x2212, 0x2260, 0x2264, 0x2265, 0x2248, 0x221E, 0x221A, 0x03C0, 0x2030, 0x2070, 0x2074, 0x2075, 0x2076, 0x2077, 0x2078, 0x2079,
  0x2190, 0x2191, 0x2192, 0x2193, 0x2194, 0x2195, 0x21D0, 0x21D2, 0x21D4, 0x2122, 0x2020, 0x2021, 0x2023, 0x25A0, 0x25A1, 0x25CF, 0x25CB, 0x2605, 0x2606, 0x2713, 0x2717,
  0x0180, 0x0192, 0x01A0, 0x01A1, 0x01AF, 0x01B0, 0x01CD, 0x01CE, 0x01CF, 0x01D0, 0x01D1, 0x01D2, 0x01D3, 0x01D4, 0x0218, 0x0219, 0x021A, 0x021B,
];
const UI_SET = new Set(UI_EXTRA);
const uiChar = (cp) => (cp >= 0x20 && cp <= 0x7e) || (cp >= 0xa1 && cp <= 0xff && cp !== 0xad) || cp === 0x0a || UI_SET.has(cp);

const enc = new TextEncoder();
const bytes = (s) => enc.encode(s).length;

/** Characters in the text that the X4's own UI font cannot draw. */
export function unsupportedChars(text) {
  const out = new Set();
  for (const ch of text) if (!uiChar(ch.codePointAt(0))) out.add(ch);
  return [...out];
}

function oneLine(s) { return String(s || "").replace(/\s*\r?\n\s*/g, " / ").replace(/\s+/g, " ").trim(); }
function rowSafe(s) { return oneLine(s).replace(/\|/g, "/").replace(/#(?=\d)/g, "No. ").replace(/#/g, ""); }
function clipBytes(s, max) {
  if (bytes(s) <= max) return s;
  let out = "";
  for (const ch of s) { if (bytes(out + ch + "…") > max) break; out += ch; }
  return out + "…";
}

/** Why a card cannot be a plain TEXT card, or null if it can. */
export function textModeProblem(card) {
  const all = `${card.front}\n${card.back}\n${card.hint || ""}`;
  const bad = unsupportedChars(all);
  if (bad.length) {
    const scripts = [];
    if (bad.some((c) => /[\u0900-\u097f]/.test(c))) scripts.push("Devanagari");
    if (bad.some((c) => /[\u0a80-\u0aff]/.test(c))) scripts.push("Gujarati");
    const other = bad.filter((c) => !/[\u0900-\u097f\u0a80-\u0aff]/.test(c));
    if (other.length) scripts.push(other.slice(0, 5).join(" "));
    return `uses characters the X4 text font lacks (${scripts.join(", ")})`;
  }
  if (/#/.test(all)) return "contains # (starts a comment on the X4)";
  if (bytes(oneLine(card.front)) > FIELD_LIMIT || bytes(oneLine(card.back)) > FIELD_LIMIT) return "is longer than the X4 text card limit";
  return null;
}

/** "auto" picks TEXT unless any card needs an image. */
export function topicKind(deck) {
  if (deck.mode === "text" || deck.mode === "image") return deck.mode;
  return deck.cards.some((c) => textModeProblem(c)) ? "image" : "text";
}

export function safeFolder(s) {
  const f = String(s || "").toUpperCase().replace(/[^A-Z0-9_-]/g, "").slice(0, 8);
  return f || "TOPIC";
}

// ---------- X4B rendering ----------
let fontsReady = null;
export function loadCardFonts(base = "../fonts/noto/") {
  if (fontsReady) return fontsReady;
  const faces = [
    new FontFace("X4 Card Latin", `url(${base}NotoSans-Regular.ttf)`),
    new FontFace("X4 Card Devanagari", `url(${base}NotoSansDevanagari-Regular.ttf)`),
    new FontFace("X4 Card Gujarati", `url(${base}NotoSansGujarati-Regular.ttf)`),
  ];
  fontsReady = Promise.all(faces.map((f) => f.load().then((ff) => document.fonts.add(ff)).catch(() => null)));
  return fontsReady;
}
const STACK = `"X4 Card Latin", "X4 Card Devanagari", "X4 Card Gujarati", "Noto Sans", sans-serif`;

const segmenter = typeof Intl !== "undefined" && Intl.Segmenter ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;
const graphemes = (s) => (segmenter ? [...segmenter.segment(s)].map((g) => g.segment) : [...s]);

function wrap(ctx, text, maxWidth) {
  const lines = [];
  for (const para of String(text).split(/\r?\n/)) {
    if (!para.trim()) { lines.push(""); continue; }
    let line = "";
    for (const word of para.split(/\s+/).filter(Boolean)) {
      const trial = line ? line + " " + word : word;
      if (ctx.measureText(trial).width <= maxWidth) { line = trial; continue; }
      if (line) lines.push(line);
      if (ctx.measureText(word).width <= maxWidth) { line = word; continue; }
      line = "";
      for (const g of graphemes(word)) {
        if (ctx.measureText(line + g).width > maxWidth && line) { lines.push(line); line = g; } else line += g;
      }
    }
    if (line) lines.push(line);
  }
  return lines;
}

/** Draw one side of a card on a 480x800 canvas. */
export function drawCard(canvas, { deckTitle, side, text, hint, index, total }) {
  canvas.width = W; canvas.height = H;
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = "#000"; ctx.textBaseline = "alphabetic";
  const pad = 28;
  // header
  ctx.font = `600 20px ${STACK}`;
  const head = wrap(ctx, deckTitle || "Flashcards", W - pad * 2 - 90)[0] || "";
  ctx.fillText(head, pad, 46);
  ctx.textAlign = "right"; ctx.fillText(`${index}/${total}`, W - pad, 46); ctx.textAlign = "left";
  ctx.fillRect(pad, 62, W - pad * 2, 2);
  ctx.font = `600 18px ${STACK}`;
  ctx.fillText(side === "back" ? "ANSWER" : "QUESTION", pad, 100);
  // body: largest size that fits
  const top = 130, bottomLimit = H - (hint ? 150 : 90);
  let size = 44, lines, lh;
  for (; size >= 18; size -= 2) {
    ctx.font = `400 ${size}px ${STACK}`;
    lines = wrap(ctx, text, W - pad * 2);
    lh = Math.round(size * 1.45);
    if (lines.length * lh <= bottomLimit - top) break;
  }
  const blockH = lines.length * lh;
  let y = top + Math.max(0, Math.floor((bottomLimit - top - blockH) / 2)) + size;
  for (const l of lines) { if (y > bottomLimit + size) break; ctx.fillText(l, pad, y); y += lh; }
  // hint and footer
  if (hint) {
    ctx.fillRect(pad, H - 140, 60, 2);
    ctx.font = `400 20px ${STACK}`;
    wrap(ctx, "Hint: " + hint, W - pad * 2).slice(0, 2).forEach((l, i) => ctx.fillText(l, pad, H - 108 + i * 28));
  }
  ctx.fillRect(pad, H - 52, W - pad * 2, 1);
  ctx.font = `400 17px ${STACK}`;
  ctx.fillText(side === "back" ? "OK: show question · Left/Right: change card" : "OK: show answer · Left/Right: change card", pad, H - 22);
  return { canvas, clipped: lines.length * lh > bottomLimit - top };
}

export function canvasToX4B(canvas) {
  const { data } = canvas.getContext("2d").getImageData(0, 0, W, H);
  const out = new Uint8Array(12 + STRIDE * H);
  out.set([0x58, 0x34, 0x42, 0x31, W & 255, W >> 8, H & 255, H >> 8, STRIDE, 0, 1, 0]);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const k = (y * W + x) * 4;
      const lum = 0.299 * data[k] + 0.587 * data[k + 1] + 0.114 * data[k + 2];
      if (lum < 140) out[12 + y * STRIDE + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  return out;
}

// ---------- topic building ----------
function chunkRows(rows, header) {
  const chunks = [];
  let cur = [], size = bytes(header);
  for (const r of rows) {
    const n = bytes(r) + 1;
    if (cur.length && size + n > CARDS_LIMIT) { chunks.push(cur); cur = []; size = bytes(header); }
    cur.push(r); size += n;
  }
  if (cur.length) chunks.push(cur);
  return chunks;
}

/**
 * Build files for the given decks. Returns { files: [{name, data}], indexRows, warnings }.
 * existingIndex: text of the card's current INDEX.TXT to merge (optional).
 * onProgress(done, total) is called while rendering image cards.
 */
export async function buildX4Export(decks, { existingIndex = "", includeApp = true, onProgress } = {}) {
  const root = "VAACHAK/APPS/FLASHCRD/";
  const files = [];
  const warnings = [];
  const indexRows = [];
  const usedFolders = new Set();
  const imageTotal = decks.filter((d) => topicKind(d) === "image").reduce((n, d) => n + d.cards.length, 0);
  let imagesDone = 0;
  if (imageTotal) await loadCardFonts();
  const canvas = document.createElement("canvas");

  const claimFolder = (want) => {
    let f = safeFolder(want);
    if (!usedFolders.has(f)) { usedFolders.add(f); return f; }
    for (let i = 2; i < 100; i++) {
      const c = f.slice(0, 6) + String(i).padStart(2, "0");
      if (!usedFolders.has(c)) { usedFolders.add(c); return c; }
    }
    throw new Error("Too many topics with the folder name " + f);
  };

  for (const deck of decks) {
    const cards = deck.cards.filter((c) => String(c.front).trim() && String(c.back).trim());
    if (!cards.length) { warnings.push(`${deck.title}: no complete cards, skipped.`); continue; }
    const kind = topicKind(deck);
    const name = rowSafe(deck.title || deck.folder).slice(0, 80) || "Flashcards";
    let rows;
    const images = [];
    if (kind === "text") {
      const header = "# question|answer|hint\n";
      rows = cards.map((c) => {
        const f = rowSafe(c.front), b = rowSafe(c.back), h = rowSafe(c.hint);
        if (bytes(f) > FIELD_LIMIT || bytes(b) > FIELD_LIMIT) warnings.push(`${deck.title}: a long card was shortened to fit the X4 text limit.`);
        return [clipBytes(f, FIELD_LIMIT), clipBytes(b, FIELD_LIMIT), clipBytes(h, HINT_LIMIT)].join("|").replace(/\|+$/, "");
      });
      const chunks = chunkRows(rows, header);
      chunks.forEach((chunk, i) => {
        const folder = claimFolder(chunks.length > 1 ? safeFolder(deck.folder).slice(0, 6) + String(i + 1).padStart(2, "0") : deck.folder);
        const label = chunks.length > 1 ? `${name} (${i + 1}/${chunks.length})` : name;
        files.push({ name: `${root}TOPICS/${folder}/CARDS.TXT`, data: header + chunk.join("\n") + "\n" });
        indexRows.push(`${folder}|${label}|TEXT`);
      });
    } else {
      const header = "# IMG|front image|back image|label\n";
      rows = [];
      for (let i = 0; i < cards.length; i++) {
        const c = cards[i];
        const id = String(i + 1).padStart(4, "0");
        const common = { deckTitle: deck.title, hint: c.hint, index: i + 1, total: cards.length };
        const f = drawCard(canvas, { ...common, side: "front", text: c.front });
        images.push([`Q${id}.X4B`, canvasToX4B(canvas)]);
        const b = drawCard(canvas, { ...common, side: "back", text: c.back });
        images.push([`A${id}.X4B`, canvasToX4B(canvas)]);
        if (f.clipped || b.clipped) warnings.push(`${deck.title}: card ${i + 1} is too long for one screen and is cut off. Shorten it or split it.`);
        rows.push(`IMG|IMG/Q${id}.X4B|IMG/A${id}.X4B|${clipBytes(rowSafe(c.hint || c.tag || ""), 40)}`.replace(/\|$/, ""));
        imagesDone++;
        if (onProgress && (imagesDone % 5 === 0 || imagesDone === imageTotal)) { onProgress(imagesDone, imageTotal); await new Promise((r) => setTimeout(r)); }
      }
      const chunks = chunkRows(rows, header);
      let offset = 0;
      chunks.forEach((chunk, i) => {
        const folder = claimFolder(chunks.length > 1 ? safeFolder(deck.folder).slice(0, 6) + String(i + 1).padStart(2, "0") : deck.folder);
        const label = chunks.length > 1 ? `${name} (${i + 1}/${chunks.length})` : name;
        files.push({ name: `${root}TOPICS/${folder}/CARDS.TXT`, data: header + chunk.join("\n") + "\n" });
        for (const [n, d] of images.slice(offset * 2, (offset + chunk.length) * 2)) files.push({ name: `${root}TOPICS/${folder}/IMG/${n}`, data: d });
        offset += chunk.length;
        indexRows.push(`${folder}|${label}|IMAGE`);
      });
    }
  }

  // INDEX.TXT: keep the card's other topics, replace ones with the same folder.
  const kept = [];
  for (const line of String(existingIndex).split(/\r?\n/)) {
    const t = line.split("#")[0].trim();
    if (!t) continue;
    const folder = t.split("|")[0].trim().toUpperCase();
    if (!usedFolders.has(folder)) kept.push(t);
  }
  const index = ["# folder|display name|type", ...kept, ...indexRows].join("\n") + "\n";
  if (bytes(index) > INDEX_LIMIT) warnings.push(`INDEX.TXT is ${bytes(index)} bytes; the X4 reads only the first ${INDEX_LIMIT}. Remove some topics.`);
  files.unshift({ name: `${root}TOPICS/INDEX.TXT`, data: index });
  if (includeApp) files.unshift({ name: `${root}APP.TOM`, data: APP_TOM }, { name: `${root}MAIN.LUA`, data: MAIN_LUA });
  return { files, indexRows, warnings: [...new Set(warnings)] };
}

/** Two-column TSV (front, back) as used by Anki and CrossPoint forks. */
export function toTsv(cards) {
  const cell = (s) => String(s || "").replace(/\t/g, " ").replace(/\s*\r?\n\s*/g, " / ");
  return cards.filter((c) => c.front && c.back).map((c) => `${cell(c.front)}\t${cell(c.back)}`).join("\n") + "\n";
}
