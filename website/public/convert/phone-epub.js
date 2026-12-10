// "EPUB for phones": a plain EPUB 3 made from UTF-8 text, tagged with its language,
// for phone and tablet readers such as Vaachak Leisure. No X4 cache, no fonts embedded:
// phone readers shape Indian scripts themselves.

/** Languages a phone EPUB can be tagged with, in the order the page lists them. */
export const PHONE_LANGUAGES = [
  ["hi", "Hindi"], ["mr", "Marathi"], ["sa", "Sanskrit"], ["ne", "Nepali"], ["kok", "Konkani"],
  ["gu", "Gujarati"], ["bn", "Bengali"], ["as", "Assamese"], ["pa", "Punjabi"], ["or", "Odia"],
  ["ta", "Tamil"], ["te", "Telugu"], ["kn", "Kannada"], ["ml", "Malayalam"], ["sat", "Santali"],
  ["mni", "Manipuri"], ["en", "English"],
];

// The language a script most likely means. Devanagari cannot tell Hindi, Marathi and
// Sanskrit apart, so it says Hindi, as Vaachak Leisure does; the page lets the reader change it.
const SCRIPT_LANGUAGE = {
  devanagari: "hi", gujarati: "gu", bengali: "bn", gurmukhi: "pa", odia: "or", tamil: "ta",
  telugu: "te", kannada: "kn", malayalam: "ml", olchiki: "sat", meeteimayek: "mni",
};

/** The language of the script with the most characters in an auditText() result; "en" when none. */
export function languageFor(audit) {
  let best = null;
  for (const [key, count] of Object.entries(audit.scripts || {})) {
    if (count > 0 && SCRIPT_LANGUAGE[key] && (!best || count > audit.scripts[best])) best = key;
  }
  return best ? SCRIPT_LANGUAGE[best] : "en";
}

/**
 * Paragraphs of a TXT book. Blank lines separate paragraphs; a file that has hardly any blank
 * lines is taken to put one paragraph on each line.
 */
export function paragraphsOf(text) {
  const lines = text.replace(/\r\n?/g, "\n").replace(/^﻿/, "").split("\n");
  const blank = lines.filter((l) => l.trim() === "").length;
  const byBlankLines = blank * 20 >= lines.length;
  const out = [];
  let current = [];
  const flush = () => { if (current.length) out.push(current.join(" ")); current = []; };
  for (const raw of lines) {
    const line = raw.trim();
    if (!line) { flush(); continue; }
    if (byBlankLines) current.push(line);
    else { flush(); current.push(line); }
  }
  flush();
  return out;
}

// Words that start a chapter heading in the languages the converter handles.
const HEADING = new RegExp(
  "^(chapter|part|book|अध्याय|प्रकरण|भाग|सर्ग|काण्ड|कांड|પ્રકરણ|અધ્યાય|ভাগ|অধ্যায়|পরিচ্ছেদ|অধ্যায|" +
  "அத்தியாயம்|பாகம்|அதிகாரம்|అధ్యాయం|భాగం|ಅಧ್ಯಾಯ|അധ്യായം|ਅਧਿਆਇ|ଅଧ୍ୟାୟ)(\\s|[.:\\-–—]|[0-9०-९૦-૯০-৯௦-௯౦-౯]|$)",
  "iu",
);

/** True for a short line that names a chapter, such as "अध्याय 3" or "Chapter IV". */
export function isHeading(paragraph) {
  return paragraph.length <= 60 && HEADING.test(paragraph.trim());
}

const MAX_SECTION_CHARS = 60_000;

/** Splits paragraphs into sections at chapter headings, and at about 60,000 characters. */
export function sectionsOf(paragraphs) {
  const sections = [];
  let current = null;
  for (const p of paragraphs) {
    const heading = isHeading(p);
    if (!current || heading || current.chars >= MAX_SECTION_CHARS) {
      current = { title: heading ? p.trim() : null, paragraphs: [], chars: 0 };
      sections.push(current);
      if (heading) continue;
    }
    current.paragraphs.push(p);
    current.chars += p.length;
  }
  return sections;
}

export function escapeXml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&apos;" })[c])
    // Characters XML 1.0 does not allow.
    .replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F￾￿]/g, "");
}

function xhtml(lang, title, body) {
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="${lang}" xml:lang="${lang}">
<head><meta charset="UTF-8"/><title>${escapeXml(title)}</title><link rel="stylesheet" type="text/css" href="style.css"/></head>
<body>
${body}
</body>
</html>
`;
}

/**
 * The files of an EPUB 3 for phones, ready for makeZip() (mimetype first, as EPUB requires).
 * book: { title, author?, language, text, identifier?, modified? (ISO time) }.
 */
export function buildPhoneEpub(book) {
  const lang = book.language || "en";
  const title = (book.title || "").trim() || "Untitled";
  const author = (book.author || "").trim();
  const id = book.identifier || `urn:uuid:${crypto.randomUUID()}`;
  const modified = (book.modified || new Date().toISOString()).replace(/\.\d+Z$/, "Z");
  const sections = sectionsOf(paragraphsOf(book.text || ""));
  if (!sections.length) throw new Error("The book has no text.");

  const files = [
    { name: "mimetype", data: "application/epub+zip" },
    {
      name: "META-INF/container.xml",
      data: `<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
`,
    },
    {
      name: "OEBPS/style.css",
      // No letter spacing or hyphenation: both break up conjuncts and vowel signs in Indian scripts.
      data: "body { margin: 0 4%; line-height: 1.6; }\np { margin: 0 0 0.8em; text-indent: 0; }\nh1, h2 { text-align: center; hyphens: none; }\n",
    },
  ];

  const nav = [];
  sections.forEach((s, i) => {
    const name = `s${String(i + 1).padStart(3, "0")}.xhtml`;
    const heading = s.title || (sections.length === 1 ? title : `${title} · ${i + 1}`);
    const body = [
      s.title ? `<h2>${escapeXml(s.title)}</h2>` : (i === 0 ? `<h1>${escapeXml(title)}</h1>` : ""),
      ...s.paragraphs.map((p) => `<p>${escapeXml(p)}</p>`),
    ].filter(Boolean).join("\n");
    files.push({ name: `OEBPS/${name}`, data: xhtml(lang, heading, body) });
    nav.push({ name, heading });
  });

  files.push({
    name: "OEBPS/nav.xhtml",
    data: xhtml(lang, title, `<nav epub:type="toc" id="toc"><h1>${escapeXml(title)}</h1>\n<ol>\n${
      nav.map((n) => `<li><a href="${n.name}">${escapeXml(n.heading)}</a></li>`).join("\n")
    }\n</ol></nav>`),
  });

  files.push({
    name: "OEBPS/content.opf",
    data: `<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id" xml:lang="${lang}">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="book-id">${escapeXml(id)}</dc:identifier>
    <dc:title>${escapeXml(title)}</dc:title>
${author ? `    <dc:creator>${escapeXml(author)}</dc:creator>\n` : ""}    <dc:language>${lang}</dc:language>
    <meta property="dcterms:modified">${modified}</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="css" href="style.css" media-type="text/css"/>
${nav.map((n, i) => `    <item id="s${i + 1}" href="${n.name}" media-type="application/xhtml+xml"/>`).join("\n")}
  </manifest>
  <spine>
${nav.map((_, i) => `    <itemref idref="s${i + 1}"/>`).join("\n")}
  </spine>
</package>
`,
  });
  return files;
}

/** A file name for the phone EPUB, keeping letters of any script. */
export function phoneFileName(title) {
  const stem = (title || "").normalize("NFC").replace(/[\\/:*?"<>|\u0000-\u001F]+/g, " ").trim().replace(/\s+/g, " ").slice(0, 80);
  return (stem || "book") + ".epub";
}
