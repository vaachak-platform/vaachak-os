// Scripts and languages supported by the X4 prepared-book cache and the tool pages.
// Font ids, file prefixes and ranges match tools/prepared_txt_real_vfnt (Script) and
// target-xteink-x4 reader/prepared_txt.rs (FONT_PREFIXES).
export const SCRIPTS = [
  { id: 1, key: "latin", name: "Latin", prefix: "L", file: "NotoSans-Regular.ttf", languages: ["English"], size: 18, ranges: [] },
  { id: 2, key: "devanagari", name: "Devanagari", prefix: "D", file: "NotoSansDevanagari-Regular.ttf", languages: ["Hindi", "Marathi", "Sanskrit", "Nepali", "Konkani", "Maithili", "Bodo", "Dogri"], size: 22, ranges: [[0x0900, 0x097f], [0x1cd0, 0x1cff], [0xa8e0, 0xa8ff], [0x11b00, 0x11b5f]] },
  { id: 3, key: "gujarati", name: "Gujarati", prefix: "G", file: "NotoSansGujarati-Regular.ttf", languages: ["Gujarati"], size: 22, ranges: [[0x0a80, 0x0aff]] },
  { id: 4, key: "bengali", name: "Bengali", prefix: "B", file: "NotoSansBengali-Regular.ttf", languages: ["Bengali", "Assamese", "Manipuri"], size: 22, ranges: [[0x0980, 0x09ff]] },
  { id: 5, key: "gurmukhi", name: "Gurmukhi", prefix: "U", file: "NotoSansGurmukhi-Regular.ttf", languages: ["Punjabi"], size: 22, ranges: [[0x0a00, 0x0a7f]] },
  { id: 6, key: "odia", name: "Odia", prefix: "O", file: "NotoSansOriya-Regular.ttf", languages: ["Odia"], size: 22, ranges: [[0x0b00, 0x0b7f]] },
  { id: 7, key: "tamil", name: "Tamil", prefix: "T", file: "NotoSansTamil-Regular.ttf", languages: ["Tamil"], size: 22, ranges: [[0x0b80, 0x0bff], [0x11fc0, 0x11fff]] },
  { id: 8, key: "telugu", name: "Telugu", prefix: "E", file: "NotoSansTelugu-Regular.ttf", languages: ["Telugu"], size: 22, ranges: [[0x0c00, 0x0c7f]] },
  { id: 9, key: "kannada", name: "Kannada", prefix: "K", file: "NotoSansKannada-Regular.ttf", languages: ["Kannada"], size: 22, ranges: [[0x0c80, 0x0cff]] },
  { id: 10, key: "malayalam", name: "Malayalam", prefix: "M", file: "NotoSansMalayalam-Regular.ttf", languages: ["Malayalam"], size: 22, ranges: [[0x0d00, 0x0d7f]] },
  { id: 11, key: "olchiki", name: "Ol Chiki", prefix: "S", file: "NotoSansOlChiki-Regular.ttf", languages: ["Santali"], size: 22, ranges: [[0x1c50, 0x1c7f]] },
  { id: 12, key: "meeteimayek", name: "Meetei Mayek", prefix: "N", file: "NotoSansMeeteiMayek-Regular.ttf", languages: ["Manipuri"], size: 22, ranges: [[0xabc0, 0xabff], [0xaae0, 0xaaff]] },
];

export const FONT_BASE = new URL("../fonts/noto/", import.meta.url).href;
export const byId = new Map(SCRIPTS.map((s) => [s.id, s]));
export const byKey = new Map(SCRIPTS.map((s) => [s.key, s]));

/** Script of one code point by Unicode block; null for Latin and common characters. */
export function scriptOf(cp) {
  for (let i = 1; i < SCRIPTS.length; i++) {
    for (const [a, b] of SCRIPTS[i].ranges) if (cp >= a && cp <= b) return SCRIPTS[i];
  }
  return null;
}

/** Non-Latin scripts used in a string, in table order. */
export function scriptsIn(text) {
  const found = new Set();
  for (const ch of text) { const s = scriptOf(ch.codePointAt(0)); if (s) found.add(s.id); }
  return SCRIPTS.filter((s) => found.has(s.id));
}
