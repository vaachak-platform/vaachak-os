// vaachak.org dictionary pack builder and checker.
import { buildPack, checkPack, normalizeWord, rebuildIndex, lookupInPack } from "./dictpack.js";
import { makeZip, openZip, download } from "../assets/zip.js";

const $ = (id) => document.getElementById(id);
let built = null;
let lookup = null;
let checkedFiles = null;

function setStatus(el, text, kind = "") {
  el.textContent = text;
  el.className = "status" + (kind ? " " + kind : "");
}

function stat(label, value) {
  const d = document.createElement("div");
  d.className = "stat";
  const s = document.createElement("span"); s.textContent = label;
  const b = document.createElement("b"); b.textContent = value;
  d.append(s, b);
  return d;
}

async function buildFrom(file) {
  setStatus($("build-status"), `Reading ${file.name}…`);
  $("built").hidden = true;
  try {
    const dictionary = JSON.parse(await file.text());
    await new Promise((r) => setTimeout(r, 20));
    const pack = buildPack(dictionary);
    const check = checkPack(new Map(pack.files.map((f) => [f.name, f.data])));
    if (!check.ok) throw new Error("The built pack failed its own check: " + check.errors[0]);
    built = pack;
    lookup = new Map(Object.entries(dictionary).map(([w, d]) => [normalizeWord(w), d]));
    $("stats").replaceChildren(
      stat("Words", pack.words.toLocaleString()),
      stat("Shards", pack.shards.toLocaleString()),
      stat("Largest shard", `${(pack.largest / 1024).toFixed(1)} KB`),
    );
    $("built").hidden = false;
    setStatus($("build-status"), "Done. Every shard is under the X4's 16 KB limit.", "ok");
  } catch (err) {
    built = null;
    const msg = err instanceof SyntaxError ? `This is not valid JSON: ${err.message}` : err.message || String(err);
    setStatus($("build-status"), msg, "err");
  }
}

$("file").addEventListener("change", (e) => { if (e.target.files[0]) buildFrom(e.target.files[0]); e.target.value = ""; });
const drop = $("drop");
drop.addEventListener("dragover", (e) => { e.preventDefault(); drop.classList.add("over"); });
drop.addEventListener("dragleave", () => drop.classList.remove("over"));
drop.addEventListener("drop", (e) => { e.preventDefault(); drop.classList.remove("over"); const f = e.dataTransfer.files[0]; if (f) buildFrom(f); });

$("download").addEventListener("click", () => {
  if (!built) return;
  download(makeZip(built.files.map((f) => ({ name: "VAACHAK/APPS/DICT/" + f.name, data: f.data }))), "X4-dictionary.zip");
});

$("try").addEventListener("input", () => {
  const out = $("try-out");
  const word = normalizeWord($("try").value);
  if (!word || !lookup) { out.hidden = true; return; }
  const hit = lookup.get(word);
  out.hidden = false;
  out.textContent = hit === undefined ? `${word} is not in this dictionary.` : JSON.stringify(hit, null, 2);
});

function report(files, source) {
  checkedFiles = files;
  const result = checkPack(files);
  $("checked").hidden = false;
  const repairable = !result.ok && [...files.keys()].some((n) => n.startsWith("DATA/"));
  $("repair-row").hidden = !repairable;
  $("repair-hint").hidden = !repairable;
  const log = $("check-log");
  const lines = [...result.errors.map((e) => "error: " + e), ...result.warnings.map((w) => "warning: " + w)];
  log.textContent = lines.slice(0, 200).join("\n") + (lines.length > 200 ? `\n… ${lines.length - 200} more` : "");
  log.hidden = lines.length === 0;
  if (result.ok) {
    setStatus($("check-status"), `${source}: ${result.rows} index rows, ${result.valid} readable shards.${result.warnings.length ? ` ${result.warnings.length} warning(s).` : " No problems."}`, "ok");
  } else {
    setStatus($("check-status"), `${source}: ${result.errors.length} problem(s). Rebuild the pack and replace the whole INDEX.TXT and DATA folder.`, "err");
  }
}

/** Path relative to the DICT folder: the part after ".../DICT/", or the whole path when it starts at the pack root. */
function packPath(path) {
  const parts = path.replace(/\\/g, "/").split("/").filter(Boolean);
  const at = parts.findIndex((p, i) => p.toUpperCase() === "INDEX.TXT" || (p.toUpperCase() === "DATA" && i < parts.length - 1));
  return at < 0 ? null : parts.slice(at).join("/").replace(/^data\//i, "DATA/");
}

$("check-folder").addEventListener("change", async (e) => {
  const files = new Map();
  for (const f of e.target.files) {
    const rel = packPath(f.webkitRelativePath || f.name);
    if (rel && !/(^|\/)\._/.test(rel)) files.set(rel, new Uint8Array(await f.arrayBuffer()));
  }
  e.target.value = "";
  report(files, "Folder");
});

$("check-zip").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const zip = openZip(await file.arrayBuffer());
    const files = new Map();
    for (const name of zip.names) {
      if (name.endsWith("/")) continue;
      const rel = packPath(name);
      if (rel && !/(^|\/)\._/.test(rel)) files.set(rel, await zip.read(name));
    }
    report(files, file.name);
  } catch (err) {
    setStatus($("check-status"), err.message || String(err), "err");
  }
});

$("repair").addEventListener("click", () => {
  if (!checkedFiles) return;
  const { text, rows, skipped } = rebuildIndex(checkedFiles);
  if (!rows) { setStatus($("check-status"), "No usable shards in DATA, so there is nothing to index.", "err"); return; }
  download(new Blob([text], { type: "text/plain" }), "INDEX.TXT");
  setStatus($("check-status"), `Rebuilt INDEX.TXT lists ${rows} shards${skipped.length ? `; ${skipped.length} unusable file(s) left out` : ""}. Replace the old INDEX.TXT in /VAACHAK/APPS/DICT with it.`, "ok");
});

$("try-pack").addEventListener("input", () => {
  const out = $("try-pack-out");
  const word = normalizeWord($("try-pack").value);
  if (!word || !checkedFiles) { out.hidden = true; return; }
  const hit = lookupInPack(checkedFiles, word);
  out.hidden = false;
  out.textContent = hit ? `${hit.shard}\n${JSON.stringify(hit.value, null, 2)}` : `${word} is not in this pack.`;
});

window.vaachakDictionary = { buildPack, checkPack, rebuildIndex, lookupInPack };
