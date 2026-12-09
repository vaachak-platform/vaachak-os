// Anki .apkg / .colpkg import without third-party code: a small read-only SQLite table reader
// plus note-to-card conversion (Basic and Cloze). Media is not imported.
import { openZip } from "../assets/zip.js";

// ---------- minimal SQLite reader (table b-trees only) ----------
class SQLite {
  constructor(bytes) {
    this.b = bytes;
    this.v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (new TextDecoder().decode(bytes.subarray(0, 15)) !== "SQLite format 3") throw new Error("Not an SQLite database");
    const ps = this.v.getUint16(16);
    this.pageSize = ps === 1 ? 65536 : ps;
    this.usable = this.pageSize - bytes[20];
    if (this.v.getUint32(56) > 1) throw new Error("Only UTF-8 Anki collections are supported");
    this.text = new TextDecoder("utf-8");
  }
  pageOffset(n) { return (n - 1) * this.pageSize; }
  varint(p) {
    let r = 0n;
    for (let i = 0; i < 8; i++) {
      const c = this.b[p + i];
      r = (r << 7n) | BigInt(c & 0x7f);
      if (!(c & 0x80)) return [Number(r), p + i + 1];
    }
    r = (r << 8n) | BigInt(this.b[p + 8]);
    return [Number(BigInt.asIntN(64, r)), p + 9];
  }
  payload(p, size) {
    const U = this.usable, X = U - 35;
    if (size <= X) return this.b.subarray(p, p + size);
    const M = Math.floor(((U - 12) * 32) / 255) - 23;
    const K = M + ((size - M) % (U - 4));
    const local = K <= X ? K : M;
    const out = new Uint8Array(size);
    out.set(this.b.subarray(p, p + local), 0);
    let filled = local, next = this.v.getUint32(p + local);
    while (filled < size && next) {
      const o = this.pageOffset(next);
      const take = Math.min(U - 4, size - filled);
      out.set(this.b.subarray(o + 4, o + 4 + take), filled);
      filled += take;
      next = this.v.getUint32(o);
    }
    return out;
  }
  record(buf) {
    const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
    const sub = { b: buf };
    const vi = (p) => SQLite.prototype.varint.call(sub, p);
    let [hsize, p] = vi(0);
    const types = [];
    while (p < hsize) { const [t, n] = vi(p); types.push(t); p = n; }
    let d = hsize;
    return types.map((t) => {
      let val = null;
      if (t === 0) val = null;
      else if (t >= 1 && t <= 6) {
        const len = [0, 1, 2, 3, 4, 6, 8][t];
        let n = 0n;
        for (let i = 0; i < len; i++) n = (n << 8n) | BigInt(buf[d + i]);
        val = Number(BigInt.asIntN(len * 8, n));
        d += len;
      } else if (t === 7) { val = dv.getFloat64(d); d += 8; }
      else if (t === 8) val = 0;
      else if (t === 9) val = 1;
      else if (t >= 12 && t % 2 === 0) { const n = (t - 12) / 2; val = buf.subarray(d, d + n); d += n; }
      else if (t >= 13) { const n = (t - 13) / 2; val = this.text.decode(buf.subarray(d, d + n)); d += n; }
      return val;
    });
  }
  *rows(rootPage) {
    const stack = [rootPage];
    const seen = new Set();
    while (stack.length) {
      const page = stack.pop();
      if (seen.has(page)) continue;
      seen.add(page);
      const base = this.pageOffset(page);
      const h = page === 1 ? base + 100 : base;
      const type = this.b[h];
      const cells = this.v.getUint16(h + 3);
      if (type === 0x0d) {
        for (let i = 0; i < cells; i++) {
          let p = base + this.v.getUint16(h + 8 + i * 2);
          let size, rowid;
          [size, p] = this.varint(p);
          [rowid, p] = this.varint(p);
          yield [rowid, this.record(this.payload(p, size))];
        }
      } else if (type === 0x05) {
        const kids = [];
        for (let i = 0; i < cells; i++) kids.push(this.v.getUint32(base + this.v.getUint16(h + 12 + i * 2)));
        kids.push(this.v.getUint32(h + 8));
        for (let i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
      } else {
        throw new Error("Unexpected SQLite page type " + type);
      }
    }
  }
  table(name) {
    for (const [, r] of this.rows(1)) {
      if (r[0] === "table" && r[1] === name) return { root: r[3], sql: r[4] };
    }
    return null;
  }
}

// ---------- note conversion ----------
let parserDoc = null;
export function htmlToPlain(html) {
  if (!html) return "";
  const s = String(html)
    .replace(/\[sound:[^\]]*\]/g, "")
    .replace(/\[\/?\$\$?\]|\[\/?latex\]/g, "")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/(div|p|li|tr|h[1-6])>/gi, "\n")
    .replace(/<img[^>]*>/gi, "");
  parserDoc ||= document.implementation.createHTMLDocument("");
  const el = parserDoc.createElement("div");
  el.innerHTML = s;
  return el.textContent.replace(/ /g, " ").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
}

const CLOZE = /\{\{c(\d+)::([\s\S]*?)(?:::([\s\S]*?))?\}\}/g;

/** Expand one note's fields into cards. isCloze: model type says cloze, or field text has cloze markers. */
export function noteToCards(fields, isCloze, tags = "") {
  const tag = (tags || "").trim().split(/\s+/)[0] || "";
  const text0 = fields[0] || "";
  if (isCloze || /\{\{c\d+::/.test(text0)) {
    const nums = [...new Set([...text0.matchAll(CLOZE)].map((m) => m[1]))];
    const extra = htmlToPlain(fields[1] || "");
    return nums.map((n) => {
      const front = text0.replace(CLOZE, (_, c, ans, hint) => (c === n ? `[${hint || "…"}]` : ans));
      const back = text0.replace(CLOZE, (_, c, ans) => ans);
      return { front: htmlToPlain(front), back: htmlToPlain(back) + (extra ? "\n" + extra : ""), hint: "", tag };
    });
  }
  const front = htmlToPlain(fields[0]);
  const back = htmlToPlain(fields.slice(1).find((f) => htmlToPlain(f)) || "");
  return front && back ? [{ front, back, hint: "", tag }] : [];
}

async function zstdDecompress(bytes) {
  try {
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("zstd"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch {
    throw new Error("This deck uses Anki's newer compressed format, which this browser cannot open. In Anki, export again with “Support older Anki versions” ticked.");
  }
}

/** Parse an .apkg/.colpkg ArrayBuffer. Returns { title, cards }. */
export async function importApkg(buffer) {
  const zip = openZip(buffer);
  let dbBytes;
  if (zip.has("collection.anki21b")) dbBytes = await zstdDecompress(await zip.read("collection.anki21b"));
  else if (zip.has("collection.anki21")) dbBytes = await zip.read("collection.anki21");
  else if (zip.has("collection.anki2")) dbBytes = await zip.read("collection.anki2");
  else throw new Error("No Anki collection found in this file.");
  const db = new SQLite(dbBytes);

  const clozeModels = new Set();
  let title = "";
  const col = db.table("col");
  if (col) {
    for (const [, r] of db.rows(col.root)) {
      try {
        const models = JSON.parse(r[9] || "{}");
        for (const m of Object.values(models)) if (m.type === 1) clozeModels.add(String(m.id));
        const decks = Object.values(JSON.parse(r[10] || "{}")).filter((d) => d.name && d.name !== "Default");
        if (decks.length) title = decks[0].name.split("::").pop();
      } catch { /* newer schema keeps these in separate tables */ }
    }
  }
  const notetypes = db.table("notetypes");
  if (notetypes) {
    for (const [rowid, r] of db.rows(notetypes.root)) {
      if (/cloze/i.test(r[1] || "")) clozeModels.add(String(rowid)); // id is the rowid alias
    }
  }
  if (!title) {
    const decks = db.table("decks");
    if (decks) for (const [, r] of db.rows(decks.root)) if (r[1] && r[1] !== "Default") { title = String(r[1]).split("\u001f").pop(); break; }
  }

  const notes = db.table("notes");
  if (!notes) throw new Error("This Anki file has no notes table.");
  const cards = [];
  for (const [, r] of db.rows(notes.root)) {
    const mid = String(r[2]);
    const fields = String(r[6] || "").split("\u001f");
    if (fields.length === 1 && /Please update to the latest Anki version/i.test(fields[0])) {
      throw new Error("This file only has a placeholder for old Anki versions. In Anki, export again with “Support older Anki versions” ticked.");
    }
    cards.push(...noteToCards(fields, clozeModels.has(mid), r[5]));
  }
  return { title, cards };
}
