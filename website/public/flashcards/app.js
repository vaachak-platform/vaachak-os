// vaachak.org flashcards: deck editor, study view, import and X4 export.
import { SAMPLE_DECKS } from "./decks.js";
import { importApkg } from "./anki.js";
import { buildX4Export, topicKind, textModeProblem, safeFolder, drawCard, loadCardFonts, toTsv } from "./x4.js";
import { makeZip, download } from "../assets/zip.js";

const $ = (id) => document.getElementById(id);
const STORAGE_KEY = "vaachak.flashcards.v1";
const uid = () => Math.random().toString(36).slice(2, 10);

// ---------- state ----------
let state = load();
let study = { order: [], pos: 0, back: false, missed: new Set(), got: new Set() };

function load() {
  try {
    const s = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null");
    if (s && Array.isArray(s.decks) && s.decks.length) return s;
  } catch { /* fall through */ }
  const first = cloneSample(SAMPLE_DECKS.find((d) => d.id === "hindi-basics") || SAMPLE_DECKS[0]);
  return { decks: [first], active: first.id, exportIds: [first.id] };
}
let saveTimer = 0;
function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); }
    catch { setStatus($("import-status"), "This browser would not save the decks (storage full or blocked). Export a JSON backup.", "err"); }
  }, 250);
}
function cloneSample(d) {
  return { id: uid(), title: d.title, folder: d.folder, description: d.description || "", mode: "auto", cards: d.cards.map((c) => ({ ...c })) };
}
const deck = () => state.decks.find((d) => d.id === state.active) || state.decks[0];
function newDeck(title = "New deck", cards = []) {
  const taken = new Set(state.decks.map((d) => d.folder));
  let folder = safeFolder(title.replace(/\s+/g, "")).slice(0, 8);
  for (let i = 2; taken.has(folder); i++) folder = folder.slice(0, 6) + String(i).padStart(2, "0");
  const d = { id: uid(), title, folder, description: "", mode: "auto", cards };
  state.decks.push(d);
  state.active = d.id;
  state.exportIds = [...new Set([...(state.exportIds || []), d.id])];
  return d;
}
function setStatus(el, msg, kind = "") { el.textContent = msg; el.className = "status" + (kind ? " " + kind : ""); }

// ---------- deck list ----------
function renderDecks() {
  const list = $("deck-list");
  list.replaceChildren(...state.decks.map((d) => {
    const b = document.createElement("button");
    b.type = "button"; b.className = "deck-item"; b.setAttribute("role", "listitem");
    b.setAttribute("aria-current", d.id === state.active ? "true" : "false");
    const name = document.createElement("span"); name.textContent = d.title || "Untitled";
    const meta = document.createElement("small"); meta.textContent = `${d.cards.length} cards · ${d.folder}`;
    b.append(name, meta);
    b.addEventListener("click", () => { state.active = d.id; save(); renderAll(); });
    return b;
  }));
  renderExportList();
}

function renderSampleSelect() {
  const sel = $("sample");
  const groups = new Map();
  for (const d of SAMPLE_DECKS) { if (!groups.has(d.group)) groups.set(d.group, []); groups.get(d.group).push(d); }
  for (const [g, decks] of groups) {
    const og = document.createElement("optgroup"); og.label = g;
    for (const d of decks) { const o = document.createElement("option"); o.value = d.id; o.textContent = `${d.title} (${d.cards.length})`; og.append(o); }
    sel.append(og);
  }
}

// ---------- deck editor ----------
function renderDeckFields() {
  const d = deck();
  $("deck-title").value = d.title;
  $("deck-folder").value = d.folder;
  $("deck-mode").value = d.mode || "auto";
  $("deck-desc").value = d.description || "";
  renderModeNote();
}
function renderModeNote() {
  const d = deck();
  const kind = topicKind(d);
  const reasons = d.cards.map(textModeProblem).filter(Boolean);
  let note;
  if (d.mode === "text") note = reasons.length ? `Text cards use the X4's own font. ${reasons.length} card(s) may not show correctly: one ${reasons[0]}.` : "Text cards use the X4's own font and are tiny on the SD card.";
  else if (d.mode === "image") note = "Each side is drawn as a 480 × 800 picture, so any script and longer text show as in the preview.";
  else note = kind === "image" ? `Automatic: exports as image cards, because a card ${reasons[0]}.` : "Automatic: exports as text cards, since every card fits the X4's own font.";
  $("mode-note").textContent = note;
}

function cardRow(card, i) {
  const li = document.createElement("li");
  li.className = "card-row" + (study.order[study.pos] === i ? " current" : "");
  const mk = (tag, field, ph) => {
    const el = document.createElement(tag);
    if (tag === "input") el.type = "text";
    el.value = card[field] || ""; el.placeholder = ph;
    el.setAttribute("aria-label", `Card ${i + 1} ${ph.toLowerCase()}`);
    el.addEventListener("input", () => { card[field] = el.value; save(); onCardsChanged(false); });
    el.addEventListener("focus", () => { const k = study.order.indexOf(i); if (k >= 0) { study.pos = k; study.back = field === "back"; drawStudy(); } });
    return el;
  };
  const hint = mk("input", "hint", "Hint");
  hint.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && i === deck().cards.length - 1) { e.preventDefault(); addCards(1, true); }
  });
  const del = document.createElement("button");
  del.type = "button"; del.className = "del"; del.textContent = "×"; del.setAttribute("aria-label", `Delete card ${i + 1}`);
  del.addEventListener("click", () => { deck().cards.splice(i, 1); save(); onCardsChanged(true); });
  li.append(mk("textarea", "front", "Front"), mk("textarea", "back", "Back"), hint, del);
  return li;
}
function renderCards() {
  const d = deck();
  $("card-list").replaceChildren(...d.cards.map(cardRow));
  const complete = d.cards.filter((c) => String(c.front).trim() && String(c.back).trim()).length;
  $("card-count").textContent = `${d.cards.length} cards, ${complete} complete`;
}
function addCards(n, focus) {
  const d = deck();
  for (let i = 0; i < n; i++) d.cards.push({ front: "", back: "", hint: "", tag: "" });
  save(); onCardsChanged(true);
  if (focus) { const rows = $("card-list").children; rows[rows.length - n]?.querySelector("textarea")?.focus(); }
}
function onCardsChanged(rebuild) {
  if (rebuild) { renderCards(); resetStudy(); renderDecks(); }
  else { const d = deck(); $("card-count").textContent = `${d.cards.length} cards, ${d.cards.filter((c) => String(c.front).trim() && String(c.back).trim()).length} complete`; drawStudy(); renderExportList(); }
  renderModeNote();
}

// ---------- study ----------
function resetStudy(onlyMissed = false) {
  const n = deck().cards.length;
  const all = [...Array(n).keys()].filter((i) => String(deck().cards[i].front).trim());
  study = { order: onlyMissed ? all.filter((i) => study.missed.has(i)) : all, pos: 0, back: false, missed: onlyMissed ? new Set() : new Set(), got: new Set() };
  drawStudy();
}
let fontsLoaded = false;
function drawStudy() {
  const d = deck();
  const canvas = $("card-canvas");
  const n = study.order.length;
  if (!n) {
    drawCard(canvas, { deckTitle: d.title, side: "front", text: "Add a card to start.", hint: "", index: 0, total: 0 });
    $("study-label").textContent = "No cards yet.";
    return;
  }
  study.pos = Math.max(0, Math.min(n - 1, study.pos));
  const idx = study.order[study.pos];
  const c = d.cards[idx];
  drawCard(canvas, { deckTitle: d.title, side: study.back ? "back" : "front", text: (study.back ? c.back : c.front) || "…", hint: c.hint, index: study.pos + 1, total: n });
  const kind = topicKind(d) === "image" ? "image cards" : "text cards";
  $("study-label").textContent = `Card ${study.pos + 1} of ${n} · ${study.got.size} got it · ${study.missed.size} to review · exports as ${kind}`;
  [...$("card-list").children].forEach((row, i) => row.classList.toggle("current", i === idx));
  if (!fontsLoaded) { fontsLoaded = true; loadCardFonts().then(drawStudy); }
}
const move = (delta) => { study.pos += delta; study.back = false; drawStudy(); };
const flip = () => { study.back = !study.back; drawStudy(); };
function mark(got) {
  const idx = study.order[study.pos];
  if (idx === undefined) return;
  (got ? study.got : study.missed).add(idx);
  (got ? study.missed : study.got).delete(idx);
  if (study.pos < study.order.length - 1) move(1); else drawStudy();
}
function shuffle() {
  for (let i = study.order.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [study.order[i], study.order[j]] = [study.order[j], study.order[i]]; }
  study.pos = 0; study.back = false; drawStudy();
}

// ---------- import ----------
const HEADER_WORDS = /^(front|question|term|word|q)$/i;
function splitCsvLine(text, sep) {
  const rows = []; let row = [], cell = "", q = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (q) {
      if (ch === '"') { if (text[i + 1] === '"') { cell += '"'; i++; } else q = false; }
      else cell += ch;
    } else if (ch === '"' && cell === "") q = true;
    else if (ch === sep) { row.push(cell); cell = ""; }
    else if (ch === "\n") { row.push(cell); rows.push(row); row = []; cell = ""; }
    else if (ch !== "\r") cell += ch;
  }
  if (cell || row.length) { row.push(cell); rows.push(row); }
  return rows;
}
const fromHtmlish = (s) => String(s || "").replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]+>/g, "").replace(/&nbsp;/g, " ").replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').trim();

/** Parse pasted or file text into cards. */
export function parseText(text, filename = "") {
  text = text.replace(/^﻿/, "");
  const lines = text.split(/\r?\n/);
  let sep = null, html = false;
  const body = [];
  for (const line of lines) {
    const m = /^#(separator|html|columns|deck|notetype|tags)[: ](.*)$/i.exec(line);
    if (m) {
      const k = m[1].toLowerCase(), v = m[2].trim().toLowerCase();
      if (k === "separator") sep = { tab: "\t", semicolon: ";", comma: ",", pipe: "|", space: " " }[v] || v;
      if (k === "html") html = v === "true";
      continue;
    }
    body.push(line);
  }
  const content = body.join("\n");
  const sample = body.filter((l) => l.trim() && !l.trim().startsWith("#")).slice(0, 20);
  if (!sep) {
    if (/\.tsv$/i.test(filename) || sample.some((l) => l.includes("\t"))) sep = "\t";
    else if (/^IMG\|/i.test(sample[0] || "")) throw new Error("This CARDS.TXT holds image cards. Only text cards can be imported.");
    else if (sample.length && sample.every((l) => l.includes("|"))) sep = "|";
    else if (sample.length && sample.every((l) => l.includes(";"))) sep = ";";
    else if (/\.csv$/i.test(filename) || (sample.length && sample.every((l) => l.includes(",")))) sep = ",";
  }
  let rows;
  if (!sep) {
    // alternating lines: front, back, blank line between cards
    rows = [];
    const blocks = content.split(/\n\s*\n/).map((b) => b.split("\n").filter((l) => l.trim()));
    for (const b of blocks) for (let i = 0; i + 1 < b.length; i += 2) rows.push([b[i], b[i + 1]]);
  } else if (sep === "," || sep === ";" || sep === "\t") {
    rows = splitCsvLine(content, sep);
  } else {
    rows = content.split("\n").map((l) => l.split(sep));
  }
  rows = rows.filter((r) => r.length >= 2 && !String(r[0]).trim().startsWith("#"));
  if (rows.length && HEADER_WORDS.test(String(rows[0][0]).trim())) rows.shift();
  const clean = (s) => (html || sep === "\t" ? fromHtmlish(s) : String(s || "").trim());
  return rows.map((r) => ({ front: clean(r[0]), back: clean(r[1]), hint: clean(r[2] || ""), tag: clean(r[3] || "") })).filter((c) => c.front && c.back);
}

function parseJson(text) {
  const data = JSON.parse(text);
  if (data && Array.isArray(data.decks)) return { decks: data.decks };
  const arr = Array.isArray(data) ? data : data.cards;
  if (!Array.isArray(arr)) throw new Error("JSON should be a list of {front, back} cards or a deck backup.");
  return { cards: arr.map((c) => ({ front: String(c.front ?? c.question ?? c.q ?? ""), back: String(c.back ?? c.answer ?? c.a ?? ""), hint: String(c.hint ?? ""), tag: String(c.tag ?? "") })).filter((c) => c.front && c.back), title: data.title };
}

function applyImport(cards, title, source) {
  if (!cards.length) throw new Error("No cards found. Each card needs a front and a back.");
  if ($("import-new").checked) newDeck(title || "Imported deck", cards);
  else { deck().cards.push(...cards); }
  save(); renderAll();
  setStatus($("import-status"), `Added ${cards.length} cards from ${source}.`, "ok");
}

async function importFile(file) {
  setStatus($("import-status"), `Reading ${file.name}…`);
  try {
    const name = file.name.toLowerCase();
    const stem = file.name.replace(/\.[^.]+$/, "");
    if (/\.(apkg|colpkg)$/.test(name)) {
      const { title, cards } = await importApkg(await file.arrayBuffer());
      applyImport(cards, title || stem, file.name);
    } else if (name.endsWith(".json")) {
      const r = parseJson(await file.text());
      if (r.decks) {
        const added = r.decks.filter((d) => Array.isArray(d.cards)).map((d) => newDeck(String(d.title || "Imported deck"), d.cards.map((c) => ({ front: String(c.front || ""), back: String(c.back || ""), hint: String(c.hint || ""), tag: String(c.tag || "") }))));
        added.forEach((d, i) => { const src = r.decks[i]; if (src.folder) d.folder = safeFolder(src.folder); if (src.mode) d.mode = src.mode; d.description = src.description || ""; });
        save(); renderAll();
        setStatus($("import-status"), `Restored ${added.length} decks from ${file.name}.`, "ok");
      } else applyImport(r.cards, r.title || stem, file.name);
    } else {
      applyImport(parseText(await file.text(), name), /^cards$/i.test(stem) ? "Imported deck" : stem, file.name);
    }
  } catch (err) {
    setStatus($("import-status"), err.message || String(err), "err");
  }
}

// ---------- AI prompt ----------
function renderPrompt() {
  const topic = $("ai-topic").value.trim() || "[your topic]";
  const n = $("ai-count").value, lang = $("ai-lang").value;
  $("ai-prompt").value =
`Make ${n} study flashcards about: ${topic}.
Language: ${lang}.
Reply with only the cards, one per line, no numbering and no header.
Each line: front, then a TAB character, then back, then a TAB, then a short hint (under 8 words).
Keep each front under 150 characters and each back under 200 characters. Do not use the | or # characters.
Cover the most important ideas first, and check every answer is correct.`;
}

// ---------- export ----------
function renderExportList() {
  const set = new Set(state.exportIds || []);
  $("export-list").replaceChildren(...state.decks.map((d) => {
    const l = document.createElement("label");
    const cb = document.createElement("input"); cb.type = "checkbox"; cb.checked = set.has(d.id);
    cb.addEventListener("change", () => { const s = new Set(state.exportIds || []); cb.checked ? s.add(d.id) : s.delete(d.id); state.exportIds = [...s]; save(); });
    const t = document.createElement("span"); t.textContent = d.title || "Untitled";
    const m = document.createElement("small"); m.textContent = `${d.folder} · ${topicKind(d) === "image" ? "image" : "text"}`;
    l.append(cb, t, m);
    return l;
  }));
}

async function exportX4() {
  const ids = new Set(state.exportIds || []);
  const decks = state.decks.filter((d) => ids.has(d.id));
  if (!decks.length) { setStatus($("export-status"), "Tick at least one deck to export.", "err"); return; }
  const btn = $("export-x4"); btn.disabled = true;
  $("export-warnings").replaceChildren();
  try {
    const existing = $("existing-index").files[0] ? await $("existing-index").files[0].text() : "";
    setStatus($("export-status"), "Building topics…");
    const { files, indexRows, warnings } = await buildX4Export(decks, {
      existingIndex: existing, includeApp: $("include-app").checked,
      onProgress: (done, total) => setStatus($("export-status"), `Drawing image cards: ${done} of ${total}…`),
    });
    download(makeZip(files), decks.length === 1 ? `${decks[0].folder}-X4-flashcards.zip` : "X4-flashcards.zip");
    setStatus($("export-status"), `Ready: ${indexRows.length} topic(s), ${files.length} files.`, "ok");
    $("export-warnings").replaceChildren(...warnings.map((w) => { const li = document.createElement("li"); li.textContent = w; return li; }));
  } catch (err) {
    setStatus($("export-status"), err.message || String(err), "err");
  } finally { btn.disabled = false; }
}

const fileStem = () => (deck().title || "deck").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "deck";
function exportTsv() { download(new Blob([toTsv(deck().cards)], { type: "text/tab-separated-values;charset=utf-8" }), "cards.tsv"); }
function exportCsv() {
  const q = (s) => `"${String(s || "").replace(/"/g, '""')}"`;
  const csv = ["front,back,hint,tag", ...deck().cards.filter((c) => c.front && c.back).map((c) => [c.front, c.back, c.hint, c.tag].map(q).join(","))].join("\r\n") + "\r\n";
  download(new Blob(["﻿" + csv], { type: "text/csv;charset=utf-8" }), `${fileStem()}.csv`);
}
function exportJson() {
  const data = { format: "vaachak-flashcards", version: 1, decks: state.decks.map(({ title, folder, description, mode, cards }) => ({ title, folder, description, mode, cards })) };
  download(new Blob([JSON.stringify(data, null, 1)], { type: "application/json" }), "vaachak-flashcards-backup.json");
}
function printCards() {
  const sheet = $("print-sheet");
  sheet.replaceChildren(...deck().cards.filter((c) => c.front && c.back).map((c) => {
    const row = document.createElement("div"); row.className = "print-row";
    for (const [label, text] of [["Question", c.front + (c.hint ? `\n\nHint: ${c.hint}` : "")], ["Answer", c.back]]) {
      const d = document.createElement("div"); const s = document.createElement("small"); s.textContent = label;
      d.append(s, document.createTextNode(text)); row.append(d);
    }
    return row;
  }));
  window.print();
}

// ---------- wiring ----------
function renderAll() { renderDecks(); renderDeckFields(); renderCards(); resetStudy(); }

$("new-deck").addEventListener("click", () => { newDeck(); save(); renderAll(); $("deck-title").select(); });
$("sample").addEventListener("change", (e) => {
  const s = SAMPLE_DECKS.find((d) => d.id === e.target.value);
  e.target.value = "";
  if (!s) return;
  const d = cloneSample(s);
  const taken = new Set(state.decks.map((x) => x.folder));
  for (let i = 2; taken.has(d.folder); i++) d.folder = s.folder.slice(0, 6) + String(i).padStart(2, "0");
  state.decks.push(d); state.active = d.id; state.exportIds = [...new Set([...(state.exportIds || []), d.id])];
  save(); renderAll();
});
$("delete-deck").addEventListener("click", () => {
  const d = deck();
  if (!confirm(`Delete "${d.title}" and its ${d.cards.length} cards from this browser?`)) return;
  state.decks = state.decks.filter((x) => x.id !== d.id);
  if (!state.decks.length) newDeck();
  state.active = state.decks[0].id;
  save(); renderAll();
});
$("deck-title").addEventListener("input", (e) => { deck().title = e.target.value; save(); renderDecks(); drawStudy(); });
$("deck-folder").addEventListener("input", (e) => { const v = safeFolder(e.target.value); e.target.value = e.target.value.toUpperCase().replace(/[^A-Z0-9_-]/g, ""); deck().folder = v; save(); renderDecks(); });
$("deck-mode").addEventListener("change", (e) => { deck().mode = e.target.value; save(); renderModeNote(); renderExportList(); drawStudy(); });
$("deck-desc").addEventListener("input", (e) => { deck().description = e.target.value; save(); });
$("add-card").addEventListener("click", () => addCards(1, true));
$("add-five").addEventListener("click", () => addCards(5, true));
$("dedupe").addEventListener("click", () => {
  const d = deck(); const seen = new Set(); const before = d.cards.length;
  d.cards = d.cards.filter((c) => { const k = `${c.front}`.trim().toLowerCase() + "\u0000" + `${c.back}`.trim().toLowerCase(); if (seen.has(k)) return false; seen.add(k); return true; });
  save(); onCardsChanged(true);
  setStatus($("import-status"), `Removed ${before - d.cards.length} duplicate card(s).`, "ok");
});
$("clear").addEventListener("click", () => { if (confirm("Remove every card in this deck?")) { deck().cards = []; save(); onCardsChanged(true); } });

const drop = $("drop");
$("import-file").addEventListener("change", (e) => { if (e.target.files[0]) importFile(e.target.files[0]); e.target.value = ""; });
for (const ev of ["dragenter", "dragover"]) drop.addEventListener(ev, (e) => { e.preventDefault(); drop.classList.add("over"); });
for (const ev of ["dragleave", "drop"]) drop.addEventListener(ev, () => drop.classList.remove("over"));
drop.addEventListener("drop", (e) => { e.preventDefault(); const f = e.dataTransfer.files[0]; if (f) importFile(f); });
$("paste-btn").addEventListener("click", () => {
  try { applyImport(parseText($("paste").value), "Pasted cards", "the pasted text"); $("paste").value = ""; }
  catch (err) { setStatus($("import-status"), err.message, "err"); }
});

for (const id of ["ai-topic", "ai-count", "ai-lang"]) $(id).addEventListener("input", renderPrompt);
$("ai-copy").addEventListener("click", async () => {
  try { await navigator.clipboard.writeText($("ai-prompt").value); $("ai-copied").textContent = "Copied."; }
  catch { $("ai-prompt").select(); $("ai-copied").textContent = "Select the prompt and copy it."; }
});

$("x4").addEventListener("click", flip);
$("flip").addEventListener("click", flip);
$("prev").addEventListener("click", () => move(-1));
$("next").addEventListener("click", () => move(1));
$("again").addEventListener("click", () => mark(false));
$("got").addEventListener("click", () => mark(true));
$("shuffle").addEventListener("click", shuffle);
$("review").addEventListener("click", () => { if (study.missed.size) resetStudy(true); });
document.addEventListener("keydown", (e) => {
  if (e.target.closest("input, textarea, select") || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === " ") { e.preventDefault(); flip(); }
  else if (e.key === "ArrowRight") move(1);
  else if (e.key === "ArrowLeft") move(-1);
  else if (e.key === "1") mark(false);
  else if (e.key === "2") mark(true);
});

$("export-x4").addEventListener("click", exportX4);
$("export-tsv").addEventListener("click", exportTsv);
$("export-csv").addEventListener("click", exportCsv);
$("export-json").addEventListener("click", exportJson);
$("print").addEventListener("click", printCards);

renderSampleSelect();
renderPrompt();
renderAll();
window.vaachakFlashcards = { parseText, getState: () => state };
