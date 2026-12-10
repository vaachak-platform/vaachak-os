// Build and check X4 dictionary packs (/VAACHAK/APPS/DICT): INDEX.TXT rows
// NAME|DATA/NAME.JSN and one JSON shard per word prefix, each under 16 KB so the
// X4 can load it. Words are uppercased; shard JSON has sorted keys and no spaces.

export const TARGET_SHARD_BYTES = 14 * 1024;
export const HARD_SHARD_BYTES = 16 * 1024;
const MAX_PREFIX_LEN = 5;
const NAME_RE = /^[A-Z0-9_]{1,8}$/;
const LETTER = /^\p{L}$/u;
const enc = new TextEncoder();

/** Compares strings by Unicode code point, so shard order is stable. */
export function compareCodePoints(a, b) {
  const x = [...a], y = [...b];
  const n = Math.min(x.length, y.length);
  for (let i = 0; i < n; i++) {
    const d = x[i].codePointAt(0) - y[i].codePointAt(0);
    if (d) return d;
  }
  return x.length - y.length;
}

/** Compact JSON with sorted keys at every level. */
export function stableStringify(value) {
  if (value === null || typeof value !== "object") return JSON.stringify(value) ?? "null";
  if (Array.isArray(value)) return "[" + value.map(stableStringify).join(",") + "]";
  const keys = Object.keys(value).sort(compareCodePoints);
  return "{" + keys.map((k) => JSON.stringify(k) + ":" + stableStringify(value[k])).join(",") + "}";
}

function mapJson(map) {
  const keys = [...map.keys()].sort(compareCodePoints);
  return "{" + keys.map((k) => JSON.stringify(k) + ":" + stableStringify(map.get(k))).join(",") + "}";
}

const byteLength = (s) => enc.encode(s).length;
export const normalizeWord = (word) => String(word).trim().toUpperCase();

export function prefixForWord(word, length) {
  const chars = [...normalizeWord(word)];
  if (!chars.length || !LETTER.test(chars[0])) return "OTHERS";
  const out = [];
  for (const ch of chars) {
    if (!LETTER.test(ch)) break;
    out.push(ch);
    if (out.length >= length) break;
  }
  return out.length ? out.join("") : "OTHERS";
}

const isSafeName = (name) => NAME_RE.test(name);

function groupBy(words, prefixLen, fallback) {
  const groups = new Map();
  for (const [word, details] of words) {
    let prefix = prefixForWord(word, prefixLen);
    if (!isSafeName(prefix)) prefix = fallback;
    if (!groups.has(prefix)) groups.set(prefix, new Map());
    groups.get(prefix).set(word, details);
  }
  return groups;
}

function sortedEntries(map) {
  return [...map.entries()].sort((a, b) => compareCodePoints(a[0], b[0]));
}

function splitByChunks(baseName, words) {
  const result = [];
  let current = new Map();
  let index = 1;
  const nameFor = (i) => {
    const suffix = String(i);
    const name = baseName.slice(0, 8 - suffix.length) + suffix;
    if (!isSafeName(name)) throw new Error(`Generated an unsafe shard name: ${name}`);
    return name;
  };
  for (const [word, details] of sortedEntries(words)) {
    const candidate = new Map(current);
    candidate.set(word, details);
    if (current.size && byteLength(mapJson(candidate)) > TARGET_SHARD_BYTES) {
      result.push([nameFor(index), current]);
      index += 1;
      current = new Map([[word, details]]);
    } else {
      current = candidate;
    }
  }
  if (current.size) result.push([nameFor(index), current]);
  return result;
}

function splitUntilSafe(groupName, words, prefixLen) {
  if (byteLength(mapJson(words)) <= TARGET_SHARD_BYTES) return [[groupName, words]];
  if (groupName === "OTHERS") return splitByChunks(groupName, words);
  if (prefixLen < MAX_PREFIX_LEN) {
    const sub = groupBy(words, prefixLen + 1, groupName);
    const result = [];
    for (const [name, group] of sortedEntries(sub)) result.push(...splitUntilSafe(name, group, prefixLen + 1));
    return result;
  }
  return splitByChunks(groupName, words);
}

/**
 * Builds a pack from a parsed dictionary.json object ({ word: details }).
 * Returns { files: [{ name, data }], shards, words, index } with names relative to DICT/.
 */
export function buildPack(dictionary) {
  if (!dictionary || typeof dictionary !== "object" || Array.isArray(dictionary)) {
    throw new Error("dictionary.json must hold one JSON object: { \"WORD\": definition, … }");
  }
  const normalized = new Map();
  for (const [word, details] of Object.entries(dictionary)) {
    const key = normalizeWord(word);
    if (key) normalized.set(key, details);
  }
  if (!normalized.size) throw new Error("dictionary.json has no words.");
  const shards = [];
  for (const [name, group] of sortedEntries(groupBy(normalized, 1, "OTHERS"))) {
    shards.push(...splitUntilSafe(name, group, 1));
  }
  const seen = new Set();
  for (const [name] of shards) {
    if (seen.has(name)) throw new Error(`Two shards got the same name: ${name}`);
    seen.add(name);
  }
  shards.sort((a, b) => compareCodePoints(a[0], b[0]));
  const files = [];
  const lines = [];
  let words = 0;
  let largest = 0;
  for (const [name, group] of shards) {
    const data = enc.encode(mapJson(group));
    if (data.length > HARD_SHARD_BYTES) throw new Error(`Shard ${name}.JSN is ${data.length} bytes, over the X4 limit of ${HARD_SHARD_BYTES}.`);
    files.push({ name: `DATA/${name}.JSN`, data });
    lines.push(`${name}|DATA/${name}.JSN`);
    words += group.size;
    largest = Math.max(largest, data.length);
  }
  const index = lines.join("\n") + "\n";
  files.unshift({ name: "INDEX.TXT", data: enc.encode(index) });
  return { files, shards: shards.length, words, largest, index };
}

/**
 * Checks a pack. files: Map of path relative to DICT/ (e.g. "INDEX.TXT", "DATA/A.JSN") to Uint8Array.
 * Returns { ok, rows, valid, errors, warnings }.
 */
export function checkPack(files) {
  const errors = [];
  const warnings = [];
  const dec = new TextDecoder("utf-8", { fatal: true });
  const index = files.get("INDEX.TXT");
  if (!index) return { ok: false, rows: 0, valid: 0, errors: ["INDEX.TXT is missing."], warnings };
  let text;
  try { text = dec.decode(index); } catch { return { ok: false, rows: 0, valid: 0, errors: ["INDEX.TXT is not UTF-8."], warnings }; }
  const rows = [];
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trim();
    if (!line || line.startsWith("#")) return;
    const bar = line.indexOf("|");
    if (bar < 0) { errors.push(`INDEX.TXT line ${i + 1} has no "|": ${line}`); return; }
    rows.push([i + 1, line.slice(0, bar).trim(), line.slice(bar + 1).trim()]);
  });
  if (!rows.length && !errors.length) errors.push("INDEX.TXT has no shard rows.");
  const seen = new Set();
  const referenced = new Set();
  let valid = 0;
  for (const [lineNo, name, rel] of rows) {
    if (!isSafeName(name)) errors.push(`line ${lineNo}: shard name ${name} is not 8.3-safe`);
    if (seen.has(name)) errors.push(`line ${lineNo}: shard ${name} is listed twice`);
    seen.add(name);
    if (!rel.startsWith("DATA/") || !rel.endsWith(".JSN")) { errors.push(`line ${lineNo}: path ${rel} must be DATA/<NAME>.JSN`); continue; }
    referenced.add(rel);
    const data = files.get(rel);
    if (!data) { errors.push(`missing shard for ${name}: ${rel}`); continue; }
    if (data.length > HARD_SHARD_BYTES) errors.push(`${rel} is ${data.length} bytes, over the X4 limit of ${HARD_SHARD_BYTES}`);
    let payload;
    try { payload = JSON.parse(dec.decode(data)); } catch (e) { errors.push(`${rel} is not valid JSON (${e.message})`); continue; }
    if (!payload || typeof payload !== "object" || Array.isArray(payload)) { errors.push(`${rel} is not a JSON object`); continue; }
    valid += 1;
  }
  for (const name of [...files.keys()].sort()) {
    if (name.startsWith("DATA/") && name.endsWith(".JSN") && !referenced.has(name)) warnings.push(`${name} is not listed in INDEX.TXT`);
  }
  return { ok: errors.length === 0, rows: rows.length, valid, errors, warnings };
}

/**
 * Emergency repair: an INDEX.TXT listing every usable DATA/*.JSN shard present.
 * Words in shards that are missing stay unavailable; rebuilding from dictionary.json is better.
 */
export function rebuildIndex(files) {
  const dec = new TextDecoder("utf-8", { fatal: true });
  const rows = [];
  const skipped = [];
  const names = [...files.keys()].filter((n) => /^DATA\/[^/]+\.JSN$/i.test(n)).sort();
  for (const path of names) {
    const name = path.slice(5, -4).toUpperCase();
    const data = files.get(path);
    if (!isSafeName(name)) { skipped.push(`${path}: name is not 8.3-safe`); continue; }
    if (data.length > HARD_SHARD_BYTES) { skipped.push(`${path}: ${data.length} bytes, too large`); continue; }
    try {
      const payload = JSON.parse(dec.decode(data));
      if (!payload || typeof payload !== "object" || Array.isArray(payload)) { skipped.push(`${path}: not a JSON object`); continue; }
    } catch { skipped.push(`${path}: not valid JSON`); continue; }
    rows.push(`${name}|DATA/${name}.JSN`);
  }
  return { text: rows.join("\n") + (rows.length ? "\n" : ""), rows: rows.length, skipped };
}

/** Looks a word up across every readable shard of a pack. */
export function lookupInPack(files, word) {
  const key = normalizeWord(word);
  const dec = new TextDecoder();
  for (const [path, data] of files) {
    if (!path.startsWith("DATA/")) continue;
    try {
      const payload = JSON.parse(dec.decode(data));
      if (payload && Object.prototype.hasOwnProperty.call(payload, key)) return { shard: path, value: payload[key] };
    } catch { /* reported by checkPack */ }
  }
  return null;
}
