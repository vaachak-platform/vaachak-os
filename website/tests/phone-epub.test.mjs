// Unit tests for the converter's "EPUB for phones" output. Run: node --test website/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  PHONE_LANGUAGES, languageFor, paragraphsOf, isHeading, sectionsOf, escapeXml, buildPhoneEpub, phoneFileName,
} from "../public/convert/phone-epub.js";
import { makeZip, openZip } from "../public/assets/zip.js";
import { auditText } from "../public/convert/extract.js";

const utf8 = new TextDecoder();

test("the language follows the script with the most text", () => {
  assert.equal(languageFor(auditText("ગુજરાતી ભાષા with a few English words")), "gu");
  assert.equal(languageFor(auditText("தமிழ் மொழி और हिन्दी")), "ta");
  assert.equal(languageFor(auditText("हिन्दी भाषा")), "hi");
  assert.equal(languageFor(auditText("Plain English only.")), "en");
  assert.ok(PHONE_LANGUAGES.some(([code]) => code === "mr"));
});

test("paragraphs split on blank lines, or on lines when there are none", () => {
  assert.deepEqual(paragraphsOf("﻿पहली पंक्ति\nजारी\n\nदूसरा अनुच्छेद\r\n"), ["पहली पंक्ति जारी", "दूसरा अनुच्छेद"]);
  assert.deepEqual(paragraphsOf("one\ntwo\nthree\nfour"), ["one", "two", "three", "four"]);
  assert.deepEqual(paragraphsOf("\n\n  \n"), []);
});

test("chapter headings start sections in several scripts", () => {
  for (const h of ["अध्याय 3", "अध्याय ३", "Chapter IV", "પ્રકરણ ૨", "அத்தியாயம் 1", "అధ్యాయం 5", "অধ্যায় ১"]) {
    assert.ok(isHeading(h), h);
  }
  assert.ok(!isHeading("अध्यायों के बारे में एक बहुत लंबा वाक्य जो किसी शीर्षक जैसा नहीं है और साठ अक्षरों से कहीं ज़्यादा लंबा है"));
  assert.ok(!isHeading("Partly cloudy"));
  const sections = sectionsOf(["प्रस्तावना", "अध्याय 1", "पहला", "अध्याय 2", "दूसरा"]);
  assert.deepEqual(sections.map((s) => s.title), [null, "अध्याय 1", "अध्याय 2"]);
  assert.deepEqual(sections.map((s) => s.paragraphs), [["प्रस्तावना"], ["पहला"], ["दूसरा"]]);
});

test("long text without headings is split into sections", () => {
  const big = Array.from({ length: 200 }, () => "क".repeat(1000));
  assert.equal(sectionsOf(big).length, 4);
});

test("escapeXml keeps text safe in XHTML", () => {
  assert.equal(escapeXml(`a<b & "c" 'd'>\u0001`), "a&lt;b &amp; &quot;c&quot; &apos;d&apos;&gt;");
});

test("the EPUB is a valid, language-tagged EPUB 3", async () => {
  const files = buildPhoneEpub({
    title: "गोदान", author: "प्रेमचंद", language: "hi",
    text: "भूमिका\n\nअध्याय 1\n\nहोरीराम ने दोनों बैलों को सानी-पानी देकर <घर> गए।\n\nअध्याय 2\n\nदूसरा अध्याय।\n",
    identifier: "urn:uuid:fixture", modified: "2026-12-10T12:00:00.000Z",
  });
  assert.equal(files[0].name, "mimetype");
  const zip = openZip(await makeZip(files, "application/epub+zip").arrayBuffer());
  assert.equal(zip.names[0], "mimetype");
  assert.equal(utf8.decode(await zip.read("mimetype")), "application/epub+zip");
  const opf = utf8.decode(await zip.read("OEBPS/content.opf"));
  assert.match(opf, /<dc:language>hi<\/dc:language>/);
  assert.match(opf, /<dc:title>गोदान<\/dc:title>/);
  assert.match(opf, /<dc:creator>प्रेमचंद<\/dc:creator>/);
  assert.match(opf, /<meta property="dcterms:modified">2026-12-10T12:00:00Z<\/meta>/);
  assert.equal((opf.match(/<itemref /g) || []).length, 3);
  const first = utf8.decode(await zip.read("OEBPS/s001.xhtml"));
  assert.match(first, /lang="hi" xml:lang="hi"/);
  assert.match(first, /<h1>गोदान<\/h1>/);
  const second = utf8.decode(await zip.read("OEBPS/s002.xhtml"));
  assert.match(second, /<h2>अध्याय 1<\/h2>/);
  assert.match(second, /&lt;घर&gt;/);
  const nav = utf8.decode(await zip.read("OEBPS/nav.xhtml"));
  assert.match(nav, /<a href="s003.xhtml">अध्याय 2<\/a>/);
  assert.doesNotMatch(utf8.decode(await zip.read("OEBPS/style.css")), /letter-spacing/);
});

test("no author and no text are handled", () => {
  const files = buildPhoneEpub({ title: " ", language: "ta", text: "ஒரு வரி" });
  const opf = files.find((f) => f.name === "OEBPS/content.opf").data;
  assert.doesNotMatch(opf, /dc:creator/);
  assert.match(opf, /<dc:title>Untitled<\/dc:title>/);
  assert.match(opf, /urn:uuid:[0-9a-f-]{36}/);
  assert.throws(() => buildPhoneEpub({ title: "x", language: "en", text: "\n\n" }), /no text/);
});

test("file names keep Indian letters and drop path characters", () => {
  assert.equal(phoneFileName("गोदान / भाग: 1"), "गोदान भाग 1.epub");
  assert.equal(phoneFileName(""), "book.epub");
});
