// vaachak.org sleep screens and flashcard pictures.
import { PORTRAIT_W, PORTRAIT_H, toInk, sleepBmp, flashcardX4b } from "./imgconv.js";
import { makeZip, download } from "../assets/zip.js";

const $ = (id) => document.getElementById(id);
const MAX_SLEEP = 33;
let items = []; // { name, bitmap, ink }

const settings = () => ({
  kind: $("kind").value,
  fit: $("fit").value,
  mode: $("mode").value,
  brightness: Number($("brightness").value),
  contrast: Number($("contrast").value),
  turn: $("turn").checked,
});

function setStatus(el, text, kind = "") {
  el.textContent = text;
  el.className = "status" + (kind ? " " + kind : "");
}

/** Draws a picture onto a 480 x 800 white canvas and returns its RGBA pixels. */
function portraitPixels(bitmap, { fit, turn }) {
  const canvas = document.createElement("canvas");
  canvas.width = PORTRAIT_W; canvas.height = PORTRAIT_H;
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, PORTRAIT_W, PORTRAIT_H);
  const w = bitmap.width, h = bitmap.height;
  const sideways = turn && w > h;
  // Sideways pictures are drawn in a frame turned a quarter turn clockwise, 800 wide and 480 tall.
  const areaW = sideways ? PORTRAIT_H : PORTRAIT_W;
  const areaH = sideways ? PORTRAIT_W : PORTRAIT_H;
  ctx.save();
  if (sideways) {
    ctx.translate(PORTRAIT_W, 0);
    ctx.rotate(Math.PI / 2);
  }
  const scale = (fit === "cover" ? Math.max : Math.min)(areaW / w, areaH / h);
  const dw = w * scale, dh = h * scale;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(bitmap, (areaW - dw) / 2, (areaH - dh) / 2, dw, dh);
  ctx.restore();
  return ctx.getImageData(0, 0, PORTRAIT_W, PORTRAIT_H).data;
}

function drawInk(canvas, ink) {
  canvas.width = PORTRAIT_W; canvas.height = PORTRAIT_H;
  const ctx = canvas.getContext("2d");
  const img = ctx.createImageData(PORTRAIT_W, PORTRAIT_H);
  for (let i = 0; i < ink.length; i++) {
    const c = ink[i] ? 0 : 255;
    img.data[i * 4] = img.data[i * 4 + 1] = img.data[i * 4 + 2] = c;
    img.data[i * 4 + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}

function outputNames() {
  const s = settings();
  if (s.kind === "sleep") {
    const first = Math.max(0, Math.min(32, Number($("first").value) || 0));
    return items.map((_, i) => (first + i <= 32 ? `SLEEP${String(first + i).padStart(2, "0")}.BMP` : null));
  }
  return items.map((_, i) => `${i % 2 ? "B" : "F"}${String(Math.floor(i / 2) + 1).padStart(3, "0")}.X4B`);
}

function render() {
  const s = settings();
  const names = outputNames();
  const thumbs = $("thumbs");
  thumbs.replaceChildren();
  items.forEach((item, i) => {
    item.ink = toInk(portraitPixels(item.bitmap, s), s);
    const fig = document.createElement("figure");
    const canvas = document.createElement("canvas");
    drawInk(canvas, item.ink);
    canvas.setAttribute("aria-label", `Preview of ${item.name}`);
    const cap = document.createElement("figcaption");
    const label = document.createElement("span");
    label.textContent = names[i] || "(over 33)";
    label.title = item.name;
    const rm = document.createElement("button");
    rm.type = "button";
    rm.textContent = "Remove";
    rm.addEventListener("click", () => { items.splice(i, 1); render(); });
    cap.append(label, rm);
    fig.append(canvas, cap);
    thumbs.append(fig);
  });
  $("download").disabled = items.length === 0;
  $("cards-opts").hidden = s.kind !== "cards";
  $("cards-steps").hidden = s.kind !== "cards";
  $("sleep-steps").hidden = s.kind !== "sleep";
  $("sleep-opts").hidden = s.kind !== "sleep";
  const topic = topicFolder();
  $("topic-name").textContent = topic;
  $("index-row").textContent = `${topic}|${topic.charAt(0) + topic.slice(1).toLowerCase()}|IMAGE`;
  const skipped = names.filter((n) => !n).length;
  if (skipped) setStatus($("out-status"), `The X4 shows up to 33 sleep screens. ${skipped} picture(s) past SLEEP32 are left out.`, "err");
  else setStatus($("out-status"), items.length ? `${items.length} picture(s) ready.` : "");
}

function topicFolder() {
  return ($("topic").value.toUpperCase().replace(/[^A-Z0-9_-]/g, "").slice(0, 8)) || "PICTURES";
}

async function addFiles(files) {
  const list = [...files].filter((f) => f.type.startsWith("image/") || /\.(jpe?g|png|gif|webp|bmp|avif)$/i.test(f.name));
  if (!list.length) { setStatus($("load-status"), "Those files are not pictures.", "err"); return; }
  setStatus($("load-status"), `Reading ${list.length} picture(s)…`);
  let failed = 0;
  for (const f of list) {
    try { items.push({ name: f.name, bitmap: await createImageBitmap(f) }); }
    catch { failed += 1; }
  }
  setStatus($("load-status"), failed ? `${failed} file(s) could not be read by this browser.` : "", failed ? "err" : "");
  render();
}

$("file").addEventListener("change", (e) => { addFiles(e.target.files); e.target.value = ""; });
const drop = $("drop");
drop.addEventListener("dragover", (e) => { e.preventDefault(); drop.classList.add("over"); });
drop.addEventListener("dragleave", () => drop.classList.remove("over"));
drop.addEventListener("drop", (e) => { e.preventDefault(); drop.classList.remove("over"); addFiles(e.dataTransfer.files); });
for (const id of ["kind", "fit", "mode", "turn", "first", "topic"]) $(id).addEventListener("change", render);
for (const id of ["brightness", "contrast"]) $(id).addEventListener("change", render);
$("topic").addEventListener("input", () => { $("topic-name").textContent = topicFolder(); });

$("download").addEventListener("click", () => {
  const s = settings();
  const names = outputNames();
  const files = [];
  if (s.kind === "sleep") {
    items.forEach((item, i) => { if (names[i]) files.push({ name: `VAACHAK/SLEEP/${names[i]}`, data: sleepBmp(item.ink) }); });
    download(makeZip(files), "X4-sleep-screens.zip");
    return;
  }
  const topic = topicFolder();
  const base = `VAACHAK/APPS/FLASHCRD/TOPICS/${topic}`;
  const rows = ["# IMG|front picture|back picture|label"];
  items.forEach((item, i) => files.push({ name: `${base}/IMG/${names[i]}`, data: flashcardX4b(item.ink) }));
  for (let i = 0; i < items.length; i += 2) {
    const back = i + 1 < items.length ? names[i + 1] : names[i];
    const label = items[i].name.replace(/\.[^.]+$/, "").replace(/[|#\r\n]/g, " ").slice(0, 60);
    rows.push(`IMG|IMG/${names[i]}|IMG/${back}|${label}`);
  }
  files.push({ name: `${base}/CARDS.TXT`, data: rows.join("\n") + "\n" });
  download(makeZip(files), `X4-${topic}.zip`);
});

window.vaachakImages = { toInk, sleepBmp, flashcardX4b, getItems: () => items, render };
