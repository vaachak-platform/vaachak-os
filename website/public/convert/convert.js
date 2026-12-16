// vaachak.org EPUB converter: UI glue around extract.js, the WebAssembly worker and validate.js.
import { extractEpubText, auditText } from "./extract.js";
import { validateCache, isFat83, base36 } from "./validate.js";
import { makeZip, download } from "../assets/zip.js";
import { SCRIPTS, FONT_BASE, byKey } from "../assets/scripts.js";
import { PHONE_LANGUAGES, languageFor, buildPhoneEpub, phoneFileName } from "./phone-epub.js";
import { XTC_WIDTH, XTC_HEIGHT, parseVfnt, renderPage, buildXtc, xtcFileName } from "./xtc.js";
import { WIKISOURCE_LANGUAGES, searchWikisource, fetchWorkEpub, ExportBlockedError } from "./wikisource.js";

const $ = (id) => document.getElementById(id);
const customFonts = new Map(); // script key -> File
const VARIABLE_MARKERS = ["variablefont", "[wght]", "[wdth]", "-vf.", "-vf_"];

let book = null;   // { file, bytes, text, title, audit, kind }
let result = null; // { bookId, files: Map, devicePath, log }
let previewPage = 0;
let worker = null;

function setStatus(el, msg, kind = "") {
  el.textContent = msg;
  el.className = "status" + (kind ? " " + kind : "");
}

function fnv1a(s) {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(s)) { h ^= b; h = Math.imul(h, 0x01000193) >>> 0; }
  return h >>> 0;
}

function suggestDeviceName(fileName, kind) {
  const stem = fileName.replace(/\.[^.]+$/, "");
  let base = stem.normalize("NFKD").toUpperCase().replace(/[^A-Z0-9_]/g, "").slice(0, 8);
  if (base.length < 3) base = "BK" + fnv1a(fileName).toString(16).toUpperCase().padStart(8, "0").slice(0, 6);
  return `${base}.${kind === "txt" ? "TXT" : "EPU"}`;
}

function checkDeviceName() {
  const v = $("device-path").value.trim().toUpperCase();
  const ok = isFat83(v) && /\.[A-Z0-9_]{1,3}$/.test(v);
  const extOk = !book || (book.kind === "txt" ? /\.TXT$/.test(v) : /\.(EPU|EPUB)$/.test(v));
  $("device-path").setAttribute("aria-invalid", ok && extOk ? "false" : "true");
  if (!ok) setStatus($("device-hint"), "Use 1 to 8 letters, digits or _, a dot, and a 1 to 3 letter extension, for example GARUDPUR.EPU.", "err");
  else if (!extOk) setStatus($("device-hint"), book.kind === "txt" ? "A TXT book should keep the .TXT extension." : "An EPUB book should use the .EPU extension.", "err");
  else { $("device-hint").className = "hint"; $("device-hint").innerHTML = "Up to 8 letters or digits, a dot, then up to 3 (for example <code>GARUDPUR.EPU</code>)."; }
  $("prepare").disabled = !(book && ok && extOk);
  return ok && extOk ? v : null;
}

function chip(label, value, need) {
  const c = document.createElement("span");
  c.className = "chip" + (need ? " need" : "");
  c.innerHTML = `${label} <b>${value.toLocaleString()}</b>`;
  return c;
}

async function loadBook(file) {
  result = null;
  $("result").hidden = true;
  setStatus($("prep-status"), "");
  setStatus($("load-status"), "Reading " + file.name + "…");
  try {
    const bytes = await file.arrayBuffer();
    const lower = file.name.toLowerCase();
    const stem = file.name.replace(/\.[^.]+$/, "");
    let text, title, kind;
    if (lower.endsWith(".txt")) {
      kind = "txt";
      try { text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes); }
      catch { throw new Error("This TXT file is not UTF-8. Save it as UTF-8 and try again."); }
      title = stem;
    } else {
      kind = "epub";
      ({ text, title } = await extractEpubText(bytes, stem));
    }
    const audit = auditText(text);
    book = { file, bytes, text, title, audit, kind };
    $("book").hidden = false;
    $("book-name").textContent = `${file.name} · ${(file.size / 1024).toFixed(0)} KB`;
    const used = usedScripts(audit);
    $("audit").replaceChildren(
      ...used.map((s) => chip(`${s.languages.join(", ")} (${s.name})`, audit.scripts[s.key], true)),
      chip("Latin", audit.latin_ascii, false),
      chip("Other", audit.other, false),
      chip("Lines", audit.lines, false),
    );
    $("device-path").value = suggestDeviceName(file.name, kind);
    $("title").value = title;
    $("phone-language").value = languageFor(audit);
    setStatus($("phone-status"), kind === "txt" ? "" : "This is already an EPUB: copy it to the phone as it is.");
    const names = used.map((s) => s.name);
    const list = names.length > 1 ? names.slice(0, -1).join(", ") + " and " + names[names.length - 1] : names[0];
    setStatus($("load-status"), used.length
      ? `Found ${list} text. Ready to prepare.`
      : "No Indian-script text found. The X4 can open this book without preparing it, but preparing still works.", used.length ? "ok" : "");
  } catch (err) {
    book = null;
    $("book").hidden = true;
    setStatus($("load-status"), err.message || String(err), "err");
  }
  checkDeviceName();
  $("phone-epub").disabled = !(book && book.kind === "txt");
  $("sticky-xtc").disabled = !book;
}

/** Downloads the loaded TXT book as a plain, language-tagged EPUB 3 for phone readers. */
function downloadPhoneEpub() {
  if (!book || book.kind !== "txt") return;
  try {
    const title = $("title").value.trim() || book.title;
    const files = buildPhoneEpub({
      title,
      author: $("phone-author").value,
      language: $("phone-language").value,
      text: book.text,
    });
    download(makeZip(files, "application/epub+zip"), phoneFileName(title));
    const chapters = files.filter((f) => /^OEBPS\/s\d+\.xhtml$/.test(f.name)).length;
    setStatus($("phone-status"), `Done: ${chapters} ${chapters === 1 ? "section" : "sections"}. Copy the EPUB to your phone and open it in Vaachak Leisure.`, "ok");
  } catch (err) {
    setStatus($("phone-status"), err.message || String(err), "err");
  }
}

/** Non-Latin scripts found in the book, in table order. */
function usedScripts(audit) {
  return SCRIPTS.filter((s) => s.id !== 1 && audit.scripts[s.key] > 0);
}

async function fontBytes(script) {
  const custom = customFonts.get(script.key);
  if (custom) {
    const lowered = custom.name.toLowerCase();
    if (VARIABLE_MARKERS.some((m) => lowered.includes(m))) {
      throw new Error(`${custom.name} looks like a variable font. Choose a static face such as ${script.file}.`);
    }
    return { script, name: custom.name, bytes: await custom.arrayBuffer() };
  }
  const res = await fetch(FONT_BASE + script.file);
  if (!res.ok) throw new Error(`Could not load ${script.file} (${res.status}).`);
  return { script, name: script.file, bytes: await res.arrayBuffer() };
}

function numberOption(id) {
  const v = $(id).value.trim();
  if (v === "") return null;
  const n = Number(v);
  if (!Number.isFinite(n)) throw new Error(`${id.replace("-", " ")} must be a number.`);
  return n;
}

function runWorker(message, transfer) {
  worker ||= new Worker("worker.js");
  return new Promise((resolve) => {
    worker.onmessage = (e) => resolve(e.data);
    worker.onerror = (e) => { worker = null; resolve({ ok: false, error: e.message || "The converter stopped unexpectedly." }); };
    worker.postMessage(message, transfer);
  });
}

/** Engine options shared by the X4 cache and the Sticky XTC: fonts, sizes, title and page geometry. */
function engineOptions(devicePath, geometry) {
  const indicSize = numberOption("indic-size") ?? 22;
  const options = {
    "device-path": devicePath,
    title: $("title").value.trim() || book.title,
    "latin-size": numberOption("latin-size") ?? 18,
    ...Object.fromEntries(SCRIPTS.filter((s) => s.id !== 1).map((s) => [`${s.key}-size`, indicSize])),
    ...geometry,
  };
  const lh = numberOption("line-height");
  if (lh !== null) options["line-height"] = lh;
  return options;
}

// The Sticky's XTC page: text inside fixed margins on a 480 x 800 page.
const STICKY_MARGIN_X = 16;
const STICKY_MARGIN_TOP = 24;
const STICKY_MARGIN_BOTTOM = 40;

/** Shapes the book with the same engine, draws every page, and downloads an XTC for the Sticky. */
async function downloadStickyXtc() {
  if (!book) return;
  const btn = $("sticky-xtc");
  btn.disabled = true;
  try {
    const scripts = [byKey.get("latin"), ...usedScripts(book.audit)];
    setStatus($("sticky-status"), "Loading fonts…");
    const fonts = await Promise.all(scripts.map(fontBytes));
    const options = engineOptions("BOOK.TXT", {
      "page-width": XTC_WIDTH - 2 * STICKY_MARGIN_X,
      "page-height": XTC_HEIGHT - STICKY_MARGIN_TOP - STICKY_MARGIN_BOTTOM,
      "margin-x": 0,
      "margin-y": 0,
      "word-wrap": 1,
    });
    setStatus($("sticky-status"), "Shaping and drawing pages. Large books can take a minute…");
    const res = await runWorker({ text: book.text, fonts: fonts.map((f) => [f.script.id, f.bytes]), options });
    if (!res.ok) throw new Error(res.error);
    const files = new Map(res.files);
    const summary = Object.fromEntries(res.summary.trim().split("\n").map((l) => l.split("=")));
    const count = Number(summary.pages);
    const pages = [];
    for (let p = 0; p < count; p++) {
      const vrun = files.get(`P${base36(p)}.VRN`);
      if (!vrun) throw new Error(`Page ${p + 1} is missing from the converter output.`);
      const pageFonts = {};
      for (const sc of SCRIPTS) {
        const f = files.get(`${sc.prefix}${base36(p)}.VFN`);
        if (f) pageFonts[sc.id] = { data: f, glyphs: parseVfnt(f) };
      }
      pages.push(renderPage(vrun, pageFonts, STICKY_MARGIN_X, STICKY_MARGIN_TOP));
    }
    const title = options.title;
    const xtc = buildXtc({ title, author: $("sticky-author").value.trim(), pages });
    download(new Blob([xtc], { type: "application/octet-stream" }), xtcFileName(title));
    setStatus($("sticky-status"), `Done: ${count} pages, ${(xtc.length / 1024 / 1024).toFixed(1)} MB. Copy it to the Sticky's SD card.`, "ok");
  } catch (err) {
    setStatus($("sticky-status"), err.message || String(err), "err");
  } finally {
    btn.disabled = !book;
  }
}

async function prepare() {
  const devicePath = checkDeviceName();
  if (!book || !devicePath) return;
  const btn = $("prepare");
  btn.disabled = true;
  $("result").hidden = true;
  const started = performance.now();
  try {
    const scripts = [byKey.get("latin"), ...usedScripts(book.audit)];
    setStatus($("prep-status"), "Loading fonts…");
    const fonts = await Promise.all(scripts.map(fontBytes));
    const options = engineOptions(devicePath, {
      "page-width": numberOption("page-width") ?? 464,
      "page-height": numberOption("page-height") ?? 730,
      "margin-x": numberOption("margin-x") ?? 0,
      "margin-y": numberOption("margin-y") ?? 4,
    });

    setStatus($("prep-status"), "Shaping and laying out pages. Large books can take a minute…");
    const res = await runWorker({ text: book.text, fonts: fonts.map((f) => [f.script.id, f.bytes]), options });
    if (!res.ok) throw new Error(res.error);

    const files = new Map(res.files);
    const okLines = validateCache(files, devicePath);
    const summary = Object.fromEntries(res.summary.trim().split("\n").map((l) => l.split("=")));
    const a = book.audit;
    const log = [
      `script_audit=${book.kind === "txt" ? book.file.name : "BOOK.TXT"}`,
      ...["characters", "utf8_bytes", "lines", "devanagari", "gujarati", "latin_ascii", "whitespace", "other"].map((k) => `  ${k}=${a[k]}`),
      ...usedScripts(a).filter((s) => s.id > 3).map((s) => `  ${s.key}=${a.scripts[s.key]}`),
      ...fonts.map((f) => `${f.script.key}_font=${f.name}`),
      res.summary.trim(),
      ...okLines,
      `elapsed_ms=${Math.round(performance.now() - started)}`,
    ].join("\n");
    result = { bookId: summary.book_id, files, devicePath, summary, log };
    showResult();
    setStatus($("prep-status"), `Done. ${summary.pages} pages, checked against the X4 limits.`, "ok");
  } catch (err) {
    setStatus($("prep-status"), err.message || String(err), "err");
  } finally {
    btn.disabled = false;
  }
}

function stat(label, value) {
  const d = document.createElement("div");
  d.className = "stat";
  d.innerHTML = `<span>${label}</span><b>${value}</b>`;
  return d;
}

function showResult() {
  const s = result.summary;
  let bytes = 0;
  for (const d of result.files.values()) bytes += d.length;
  $("stats").replaceChildren(
    stat("Pages", Number(s.pages).toLocaleString()),
    ...SCRIPTS.filter((x) => x.id !== 1 && Number(s[`${x.key}_pages`]) > 0).map((x) => stat(`${x.name} pages`, Number(s[`${x.key}_pages`]).toLocaleString())),
    stat("Cache size", (bytes / 1024 / 1024).toFixed(1) + " MB"),
    stat("Book ID", result.bookId),
  );
  $("out-cache").textContent = `/FCACHE/${result.bookId}/`;
  $("out-book").textContent = "/" + result.devicePath;
  $("out-book-line").hidden = !$("include-book").checked;
  $("log").textContent = result.log;
  $("result").hidden = false;
  previewPage = 0;
  drawPreview();
  $("result").scrollIntoView({ behavior: "smooth", block: "start" });
}

function downloadZip() {
  if (!result) return;
  const entries = [];
  for (const [name, data] of result.files) entries.push({ name: `FCACHE/${result.bookId}/${name}`, data });
  if ($("include-book").checked) entries.push({ name: result.devicePath, data: new Uint8Array(book.bytes) });
  const stem = result.devicePath.replace(/\.[^.]+$/, "");
  download(makeZip(entries), `${stem}-X4.zip`);
}

// Preview: draw one VRUN page with its page-local VFNT fonts, 1 bit per pixel.
function drawPreview() {
  if (!result) return;
  const pages = Number(result.summary.pages);
  previewPage = Math.max(0, Math.min(pages - 1, previewPage));
  const page = result.files.get(`P${base36(previewPage)}.VRN`);
  const v = new DataView(page.buffer, page.byteOffset, page.byteLength);
  const width = v.getUint16(12, true), height = v.getUint16(14, true);
  const canvas = $("preview");
  canvas.width = width; canvas.height = height;
  const ctx = canvas.getContext("2d");
  const img = ctx.createImageData(width, height);
  img.data.fill(255);
  const fonts = {};
  for (const sc of SCRIPTS) {
    const f = result.files.get(`${sc.prefix}${base36(previewPage)}.VFN`);
    if (f) fonts[sc.id] = { data: f, glyphs: parseVfnt(f) };
  }
  const count = v.getUint32(8, true);
  for (let i = 0; i < count; i++) {
    const o = 20 + i * 20;
    const font = fonts[v.getUint32(o, true)];
    const g = font && font.glyphs.get(v.getUint32(o + 4, true));
    if (!g) continue;
    const x0 = v.getInt16(o + 8, true), y0 = v.getInt16(o + 10, true);
    for (let y = 0; y < g.h; y++) {
      for (let x = 0; x < g.w; x++) {
        if (!(font.data[g.off + y * g.stride + (x >> 3)] & (0x80 >> (x & 7)))) continue;
        const px = x0 + x, py = y0 + y;
        if (px < 0 || py < 0 || px >= width || py >= height) continue;
        const k = (py * width + px) * 4;
        img.data[k] = img.data[k + 1] = img.data[k + 2] = 0;
      }
    }
  }
  ctx.putImageData(img, 0, 0);
  $("page-label").textContent = `Page ${previewPage + 1} of ${pages}`;
}

// Wiring
const drop = $("drop");
$("file").addEventListener("change", (e) => e.target.files[0] && loadBook(e.target.files[0]));
for (const ev of ["dragenter", "dragover"]) drop.addEventListener(ev, (e) => { e.preventDefault(); drop.classList.add("over"); });
for (const ev of ["dragleave", "drop"]) drop.addEventListener(ev, () => drop.classList.remove("over"));
drop.addEventListener("drop", (e) => { e.preventDefault(); const f = e.dataTransfer.files[0]; if (f) loadBook(f); });
$("device-path").addEventListener("input", () => { $("device-path").value = $("device-path").value.toUpperCase(); checkDeviceName(); });
$("prepare").addEventListener("click", prepare);
$("download").addEventListener("click", downloadZip);
$("phone-epub").addEventListener("click", downloadPhoneEpub);
$("sticky-xtc").addEventListener("click", downloadStickyXtc);
for (const [code, name] of PHONE_LANGUAGES) {
  const o = document.createElement("option");
  o.value = code;
  o.textContent = name;
  $("phone-language").append(o);
}
$("include-book").addEventListener("change", () => { $("out-book-line").hidden = !$("include-book").checked; });
$("prev-page").addEventListener("click", () => { previewPage--; drawPreview(); });

// Custom fonts: pick a script, then a static TTF/OTF for it.
const fontScript = $("font-script");
for (const sc of SCRIPTS) {
  const o = document.createElement("option");
  o.value = sc.key;
  o.textContent = `${sc.name} (${sc.languages.join(", ")})`;
  fontScript.append(o);
}
function renderCustomFonts() {
  $("custom-fonts").replaceChildren(...[...customFonts].map(([key, file]) => {
    const li = document.createElement("li");
    li.textContent = `${byKey.get(key).name}: ${file.name} `;
    const b = document.createElement("button");
    b.type = "button"; b.className = "btn small"; b.textContent = "Use the included font";
    b.addEventListener("click", () => { customFonts.delete(key); renderCustomFonts(); });
    li.append(b);
    return li;
  }));
}
$("font-file").addEventListener("change", (e) => {
  const f = e.target.files[0];
  if (f) { customFonts.set(fontScript.value, f); renderCustomFonts(); }
  e.target.value = "";
});
$("next-page").addEventListener("click", () => { previewPage++; drawPreview(); });

// Wikisource: search one language, then load the chosen work's WS-Export EPUB like a dropped file.
let wsSearch = null; // { language, query, offset }
for (const [code, name] of WIKISOURCE_LANGUAGES) {
  const o = document.createElement("option");
  o.value = code;
  o.textContent = name;
  $("ws-language").append(o);
}

async function runWikisourceSearch(language, query, offset) {
  setStatus($("ws-status"), "Searching…");
  $("ws-search").disabled = true;
  try {
    const page = await searchWikisource(language, query, offset);
    wsSearch = { language, query, offset, page };
    $("ws-results").replaceChildren(...page.works.map((title) => {
      const li = document.createElement("li");
      const t = document.createElement("span");
      t.textContent = title;
      t.lang = language;
      const b = document.createElement("button");
      b.type = "button"; b.className = "btn small"; b.textContent = "Use this book";
      b.addEventListener("click", () => useWikisourceWork(language, title, b));
      li.append(t, b);
      return li;
    }));
    $("ws-pages").hidden = page.nextOffset === null && page.previousOffset === null;
    $("ws-prev").disabled = page.previousOffset === null;
    $("ws-next").disabled = page.nextOffset === null;
    setStatus($("ws-status"), page.works.length ? "" : "No books found. Try another spelling or the author's name.");
  } catch (err) {
    setStatus($("ws-status"), err.message || String(err), "err");
  } finally {
    $("ws-search").disabled = false;
  }
}

async function useWikisourceWork(language, title, button) {
  button.disabled = true;
  setStatus($("ws-status"), `Asking WS-Export for ${title}. Long books can take a minute…`);
  try {
    const file = await fetchWorkEpub(language, title);
    setStatus($("ws-status"), `Loaded ${title} from Wikisource.`, "ok");
    await loadBook(file);
  } catch (err) {
    if (err instanceof ExportBlockedError) {
      const a = document.createElement("a");
      a.href = err.url; a.textContent = `Download ${title} from WS-Export`; a.rel = "noopener";
      $("ws-status").className = "status err";
      $("ws-status").replaceChildren(err.message + " ", a);
    } else {
      setStatus($("ws-status"), err.message || String(err), "err");
    }
  } finally {
    button.disabled = false;
  }
}

$("ws-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const query = $("ws-query").value;
  if (query.trim()) runWikisourceSearch($("ws-language").value, query, 0);
});
$("ws-prev").addEventListener("click", () => wsSearch && runWikisourceSearch(wsSearch.language, wsSearch.query, wsSearch.page.previousOffset));
$("ws-next").addEventListener("click", () => wsSearch && runWikisourceSearch(wsSearch.language, wsSearch.query, wsSearch.page.nextOffset));

// convert/#wikisource (linked from the Tools list) opens the Wikisource search.
function openWikisourceFromHash() {
  if (location.hash !== "#wikisource") return;
  $("wikisource").open = true;
  $("wikisource").scrollIntoView({ block: "start" });
  requestAnimationFrame(() => $("ws-query").focus({ preventScroll: true }));
}
window.addEventListener("hashchange", openWikisourceFromHash);
openWikisourceFromHash();

// Test hook: lets an automated check compare output with the command-line tool.
window.vaachakConverter = { extractEpubText, auditText, getResult: () => result };
