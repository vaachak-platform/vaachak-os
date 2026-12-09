// EPUB/TXT text extraction for the in-browser converter.
//
// This mirrors tools/font_prepare/prepare_book.py (extract_epub_text and TextExtractor)
// so that the same EPUB produces the same BOOK.TXT, and therefore the same FCACHE bytes,
// whether it is prepared on the command line or on vaachak.org.

import { openZip } from "../assets/zip.js";

// Python's `\s` and str.strip() whitespace for Unicode strings (JS `\s` differs: it adds U+FEFF
// and lacks U+001C..U+001F and U+0085).
const PY_WS = "\\t\\n\\v\\f\\r \\x1c-\\x1f\\x85\\xa0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
const WS_RUN = new RegExp("[" + PY_WS + "]+", "g");
const WS_EDGE = new RegExp("^[" + PY_WS + "]+|[" + PY_WS + "]+$", "g");
const pyStrip = (s) => s.replace(WS_EDGE, "");

const BLOCK_TAGS = new Set(["p", "div", "section", "article", "br", "h1", "h2", "h3", "h4", "h5", "h6", "li", "tr", "blockquote", "pre"]);
const SKIP_TAGS = new Set(["script", "style", "svg"]);
const RAW_TEXT_TAGS = new Set(["script", "style"]);

// html.unescape(): decode each character reference with the browser's HTML5 entity table.
const ENTITY = /&(#[0-9]+;?|#[xX][0-9a-fA-F]+;?|[^\t\n\f <&#;]{1,32};?)/g;
let decoderEl = null;
function decodeEntity(ref) {
  decoderEl ||= document.createElement("textarea");
  decoderEl.innerHTML = ref;
  return decoderEl.value;
}
export function unescapeHtml(s) {
  if (s.indexOf("&") < 0) return s;
  return s.replace(ENTITY, (m) => decodeEntity(m));
}

/** Port of prepare_book.TextExtractor: feed() + text(). */
export function htmlToText(src) {
  const parts = [];
  let skipDepth = 0;
  const newline = () => {
    if (parts.length && !parts[parts.length - 1].endsWith("\n")) parts.push("\n");
  };
  const data = (raw) => {
    if (skipDepth || !raw) return;
    const d = unescapeHtml(raw).replace(WS_RUN, " ");
    if (pyStrip(d)) parts.push(d);
  };
  const start = (tag) => {
    if (SKIP_TAGS.has(tag)) skipDepth++;
    else if (BLOCK_TAGS.has(tag)) newline();
  };
  const end = (tag) => {
    if (SKIP_TAGS.has(tag) && skipDepth) skipDepth--;
    else if (BLOCK_TAGS.has(tag)) newline();
  };

  const n = src.length;
  let i = 0;
  let textStart = 0;
  const flush = (upto) => { if (upto > textStart) data(src.slice(textStart, upto)); };
  const skipTo = (needle, from) => {
    const k = src.indexOf(needle, from);
    return k < 0 ? n : k + needle.length;
  };
  while (i < n) {
    const lt = src.indexOf("<", i);
    if (lt < 0) break;
    const next = src[lt + 1] || "";
    if (/[a-zA-Z]/.test(next)) {
      // start tag
      let j = lt + 1;
      while (j < n && !/[\t\n\r\f />\x00]/.test(src[j])) j++;
      const tag = src.slice(lt + 1, j).toLowerCase();
      let quote = "";
      while (j < n) {
        const c = src[j];
        if (quote) { if (c === quote) quote = ""; }
        else if (c === '"' || c === "'") quote = c;
        else if (c === ">") break;
        j++;
      }
      if (j >= n) { flush(lt); textStart = n; break; } // incomplete tag: Python never emits it
      flush(lt);
      const selfClosing = src[j - 1] === "/";
      start(tag);
      if (selfClosing) end(tag);
      i = j + 1;
      if (!selfClosing && RAW_TEXT_TAGS.has(tag)) {
        const close = src.toLowerCase().indexOf("</" + tag, i);
        const stop = close < 0 ? n : close;
        if (!skipDepth) data(src.slice(i, stop));
        i = stop;
      }
      textStart = i;
    } else if (next === "/") {
      const m = /^<\/([a-zA-Z][^\t\n\r\f />\x00]*)/.exec(src.slice(lt, lt + 64));
      const j = src.indexOf(">", lt);
      if (j < 0) { flush(lt); textStart = n; break; }
      flush(lt);
      if (m) end(m[1].toLowerCase());
      i = j + 1;
      textStart = i;
    } else if (next === "!") {
      flush(lt);
      if (src.startsWith("<!--", lt)) i = skipTo("-->", lt + 4);
      else if (src.startsWith("<![", lt)) i = skipTo("]>", lt + 3);
      else i = skipTo(">", lt + 2);
      textStart = i;
    } else if (next === "?") {
      flush(lt);
      i = skipTo(">", lt + 2);
      textStart = i;
    } else {
      i = lt + 1; // a literal "<" stays in the text
    }
  }
  flush(n);

  let raw = unescapeHtml(parts.join(""));
  raw = raw.replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n");
  return pyStrip(raw);
}

function localName(el) { return el.localName || el.nodeName.split(":").pop(); }
function elements(doc, name) { return [...doc.getElementsByTagName("*")].filter((e) => localName(e) === name); }
function leadingText(el) { // ElementTree's elem.text: text before the first child element
  let s = "";
  for (const node of el.childNodes) { if (node.nodeType === 1) break; if (node.nodeType === 3 || node.nodeType === 4) s += node.data; }
  return s;
}

function parseXml(bytes, label) {
  const doc = new DOMParser().parseFromString(new TextDecoder("utf-8").decode(bytes), "application/xml");
  if (doc.getElementsByTagName("parsererror").length) throw new Error(label + " is not valid XML");
  return doc;
}

function normpath(path) {
  const out = [];
  for (const seg of path.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") { if (out.length && out[out.length - 1] !== "..") out.pop(); else out.push(".."); }
    else out.push(seg);
  }
  return out.join("/") || ".";
}

function unquote(s) {
  return s.replace(/(%[0-9a-fA-F]{2})+/g, (m) => {
    const bytes = new Uint8Array(m.length / 3);
    for (let k = 0; k < bytes.length; k++) bytes[k] = parseInt(m.substr(k * 3 + 1, 2), 16);
    return new TextDecoder("utf-8").decode(bytes);
  });
}

function resolveOpfPath(opfPath, href) {
  const path = href.split("#")[0].split("?")[0].replace(/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^/]*/, "");
  const dir = opfPath.includes("/") ? opfPath.slice(0, opfPath.lastIndexOf("/")) : "";
  return normpath((dir ? dir + "/" : "") + unquote(path));
}

/** Returns { text, title } like prepare_book.extract_epub_text. */
export async function extractEpubText(buffer, fallbackTitle) {
  const zip = openZip(buffer);
  if (!zip.has("META-INF/container.xml")) throw new Error("This EPUB has no META-INF/container.xml");
  const container = parseXml(await zip.read("META-INF/container.xml"), "container.xml");
  const rootfile = elements(container, "rootfile").find((e) => e.getAttribute("full-path"));
  if (!rootfile) throw new Error("container.xml has no rootfile full-path");
  const opfPath = rootfile.getAttribute("full-path");
  const opf = parseXml(await zip.read(opfPath), opfPath);

  let title = "";
  for (const el of elements(opf, "title")) {
    const t = pyStrip(leadingText(el));
    if (t) { title = t; break; }
  }
  const manifest = new Map();
  for (const el of elements(opf, "item")) {
    const id = el.getAttribute("id");
    const href = el.getAttribute("href");
    if (id && href) manifest.set(id, [resolveOpfPath(opfPath, href), el.getAttribute("media-type") || ""]);
  }
  const spine = elements(opf, "itemref").map((e) => e.getAttribute("idref")).filter(Boolean);

  const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
  const chunks = [];
  for (const id of spine) {
    const entry = manifest.get(id);
    if (!entry) continue;
    const [href, mediaType] = entry;
    if (!mediaType.includes("html") && !/\.(xhtml|html|htm)$/i.test(href)) continue;
    if (!zip.has(href)) continue;
    const text = htmlToText(decoder.decode(await zip.read(href)));
    if (text) chunks.push(text);
  }
  if (!chunks.length) throw new Error("EPUB spine produced no extractable text");
  return { text: chunks.join("\n\n") + "\n", title: title || fallbackTitle };
}

const RANGES = {
  devanagari: [[0x0900, 0x097f], [0x1cd0, 0x1cff], [0xa8e0, 0xa8ff], [0x11b00, 0x11b5f]],
  gujarati: [[0x0a80, 0x0aff]],
};
const inRanges = (cp, ranges) => ranges.some(([a, b]) => cp >= a && cp <= b);
const PY_SPACE = new RegExp("^[" + PY_WS + "]$");

/** Port of prepare_book.audit_text. */
export function auditText(text) {
  const c = { characters: 0, utf8_bytes: new TextEncoder().encode(text).length, lines: 0, devanagari: 0, gujarati: 0, latin_ascii: 0, whitespace: 0, other: 0 };
  for (const ch of text) {
    const cp = ch.codePointAt(0);
    c.characters++;
    if (inRanges(cp, RANGES.devanagari)) c.devanagari++;
    else if (inRanges(cp, RANGES.gujarati)) c.gujarati++;
    else if (PY_SPACE.test(ch)) c.whitespace++;
    else if (cp < 128) c.latin_ascii++;
    else c.other++;
  }
  c.lines = (text.match(/\n/g) || []).length + (text ? 1 : 0);
  return c;
}
