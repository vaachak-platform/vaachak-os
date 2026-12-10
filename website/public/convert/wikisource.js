// Find a book on Wikisource from the converter page: search one language's Wikisource with the
// MediaWiki API, then fetch the work as EPUB 3 from WS-Export. Only the search words and the
// chosen title leave the browser, and only to Wikimedia.

/** Wikisources in the languages the converter prepares, in the order the page lists them. */
export const WIKISOURCE_LANGUAGES = [
  ["hi", "Hindi"], ["mr", "Marathi"], ["sa", "Sanskrit"], ["gu", "Gujarati"], ["bn", "Bengali"],
  ["as", "Assamese"], ["pa", "Punjabi"], ["or", "Odia"], ["ta", "Tamil"], ["te", "Telugu"],
  ["kn", "Kannada"], ["ml", "Malayalam"], ["en", "English"],
];

export const PAGE_SIZE = 20;
export const EXPORT_ORIGIN = "https://ws-export.wmcloud.org";

const supported = new Set(WIKISOURCE_LANGUAGES.map(([code]) => code));

function check(language) {
  if (!supported.has(language)) throw new Error("That language has no Wikisource here.");
}

/** MediaWiki full-text search of the main namespace; origin=* allows an anonymous browser call. */
export function searchUrl(language, query, offset = 0) {
  check(language);
  const params = new URLSearchParams({
    action: "query", format: "json", formatversion: "2", origin: "*",
    list: "search", srnamespace: "0", srprop: "", srlimit: String(PAGE_SIZE),
    sroffset: String(Math.max(0, offset | 0)), srsearch: query.trim(),
  });
  return `https://${language}.wikisource.org/w/api.php?${params}`;
}

/** WS-Export's EPUB 3 of a work. */
export function exportUrl(language, title) {
  check(language);
  const params = new URLSearchParams({ format: "epub-3", lang: language, page: title.replace(/ /g, "_") });
  return `${EXPORT_ORIGIN}/?${params}`;
}

/** The work a page belongs to: chapters are subpages, so "Book/Chapter 2" is "Book". */
export function workTitle(pageTitle) {
  return pageTitle.split("/")[0].trim();
}

/** A search response as works (chapters folded into their book) and the pages around it. */
export function parseSearch(json, offset = 0) {
  if (json.error) throw new Error("Wikisource could not search for that.");
  const titles = (json.query?.search || []).map((hit) => workTitle(hit.title || "")).filter(Boolean);
  const next = json.continue?.sroffset;
  return {
    works: [...new Set(titles)],
    nextOffset: Number.isInteger(next) && next > offset ? next : null,
    previousOffset: offset > 0 ? Math.max(0, offset - PAGE_SIZE) : null,
    total: json.query?.searchinfo?.totalhits ?? null,
  };
}

/** Searches [language] Wikisource. fetchImpl is for tests. */
export async function searchWikisource(language, query, offset = 0, fetchImpl = fetch) {
  if (!query.trim()) return { works: [], nextOffset: null, previousOffset: null, total: 0 };
  const res = await fetchImpl(searchUrl(language, query, offset));
  if (!res.ok) throw new Error(`Wikisource did not answer (${res.status}).`);
  return parseSearch(await res.json(), offset);
}

/** Thrown when the browser may not read WS-Export's answer; the page then offers a plain link. */
export class ExportBlockedError extends Error {
  constructor(url) {
    super("This browser could not fetch the EPUB directly. Download it from WS-Export, then drop it here.");
    this.url = url;
  }
}

/** Fetches a work's EPUB as a File named after it. fetchImpl is for tests. */
export async function fetchWorkEpub(language, title, fetchImpl = fetch) {
  const url = exportUrl(language, title);
  let res;
  try {
    res = await fetchImpl(url);
  } catch {
    // A network refusal and a missing CORS header look the same from here.
    throw new ExportBlockedError(url);
  }
  if (!res.ok) throw new Error(`WS-Export could not make this book (${res.status}). Try again later.`);
  const bytes = new Uint8Array(await res.arrayBuffer());
  // An EPUB is a ZIP; WS-Export reports a failed export as an HTML page.
  if (bytes.length < 4 || bytes[0] !== 0x50 || bytes[1] !== 0x4b) {
    throw new Error("WS-Export did not return an EPUB for this title. It may be an index or author page.");
  }
  const name = title.replace(/[\\/:*?"<>|]+/g, " ").replace(/\s+/g, " ").trim() || "wikisource";
  return new File([bytes], `${name}.epub`, { type: "application/epub+zip" });
}
