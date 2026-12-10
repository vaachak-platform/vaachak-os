// Unit tests for the converter's Wikisource search. Run: node --test website/tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  WIKISOURCE_LANGUAGES, searchUrl, exportUrl, workTitle, parseSearch, searchWikisource, fetchWorkEpub,
  ExportBlockedError,
} from "../public/convert/wikisource.js";

test("search URLs are anonymous, CORS-enabled MediaWiki API calls", () => {
  const url = new URL(searchUrl("hi", " गोदान ", 40));
  assert.equal(url.host, "hi.wikisource.org");
  assert.equal(url.pathname, "/w/api.php");
  assert.equal(url.searchParams.get("origin"), "*");
  assert.equal(url.searchParams.get("srsearch"), "गोदान");
  assert.equal(url.searchParams.get("sroffset"), "40");
  assert.equal(url.searchParams.get("srnamespace"), "0");
  assert.equal(new URL(searchUrl("ta", "x", -3)).searchParams.get("sroffset"), "0");
  assert.throws(() => searchUrl("fr", "x"), /no Wikisource/);
  assert.ok(WIKISOURCE_LANGUAGES.length >= 12);
});

test("export URLs ask WS-Export for EPUB 3", () => {
  const url = new URL(exportUrl("bn", "গীতাঞ্জলি রবীন্দ্রনাথ"));
  assert.equal(url.origin, "https://ws-export.wmcloud.org");
  assert.equal(url.searchParams.get("format"), "epub-3");
  assert.equal(url.searchParams.get("lang"), "bn");
  assert.equal(url.searchParams.get("page"), "গীতাঞ্জলি_রবীন্দ্রনাথ");
});

test("chapters fold into their book and pages know their neighbours", () => {
  assert.equal(workTitle("திருக்குறள்/அறம்"), "திருக்குறள்");
  const page = parseSearch({
    continue: { sroffset: 40 },
    query: { searchinfo: { totalhits: 57 }, search: [{ title: "गोदान/१" }, { title: "गोदान" }, { title: "निर्मला" }, {}] },
  }, 20);
  assert.deepEqual(page.works, ["गोदान", "निर्मला"]);
  assert.equal(page.nextOffset, 40);
  assert.equal(page.previousOffset, 0);
  assert.equal(page.total, 57);
  const last = parseSearch({ query: { search: [] } }, 0);
  assert.equal(last.nextOffset, null);
  assert.equal(last.previousOffset, null);
  assert.throws(() => parseSearch({ error: { code: "x" } }), /could not search/);
});

const response = (status, body) => ({
  ok: status >= 200 && status < 300, status,
  json: async () => body, arrayBuffer: async () => (body instanceof Uint8Array ? body : new TextEncoder().encode(String(body))).buffer,
});

test("searchWikisource calls the API and skips empty queries", async () => {
  const urls = [];
  const fake = async (url) => { urls.push(url); return response(200, { query: { search: [{ title: "निर्मला" }] } }); };
  assert.deepEqual((await searchWikisource("hi", "निर्मला", 0, fake)).works, ["निर्मला"]);
  assert.deepEqual((await searchWikisource("hi", "  ", 0, fake)).works, []);
  assert.equal(urls.length, 1);
  await assert.rejects(searchWikisource("hi", "x", 0, async () => response(503, {})), /did not answer \(503\)/);
});

test("fetchWorkEpub keeps only a real EPUB", async () => {
  const epub = new Uint8Array([0x50, 0x4b, 3, 4, 9]);
  const file = await fetchWorkEpub("gu", "સરસ્વતીચંદ્ર / ભાગ", async () => response(200, epub));
  assert.equal(file.name, "સરસ્વતીચંદ્ર ભાગ.epub");
  assert.ok(file.name.endsWith(".epub") && !file.name.includes("/"));
  assert.equal(file.size, 5);
  await assert.rejects(fetchWorkEpub("gu", "x", async () => response(200, "<html>failed</html>")), /did not return an EPUB/);
  await assert.rejects(fetchWorkEpub("gu", "x", async () => response(500, "")), /could not make this book \(500\)/);
  const blocked = await fetchWorkEpub("gu", "x", async () => { throw new TypeError("Failed to fetch"); }).catch((e) => e);
  assert.ok(blocked instanceof ExportBlockedError);
  assert.match(blocked.url, /^https:\/\/ws-export\.wmcloud\.org\/\?format=epub-3&lang=gu&page=x$/);
});
