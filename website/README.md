# vaachak.org website

Static site served by Cloudflare Workers static assets (`wrangler.jsonc`, `public/`).

| Path | What it is |
|------|------------|
| `public/index.html` | Project home page |
| `public/mobile/`, `study/`, `os/`, `sticky/`, `supernote/`, `supernote-study/`, `bbos10/`, `textreader/`, `sync/` | One page per Vaachak product: highlights, screenshots, tools needed and install steps. Shared styles in `public/product.css`, images in `public/img/` |
| `public/convert/` | EPUB/TXT converter for the X4 in English and eleven Indian scripts (Hindi, Marathi, Sanskrit, Nepali, Konkani, Gujarati, Bengali, Assamese, Punjabi, Odia, Tamil, Telugu, Kannada, Malayalam, Santali, Manipuri) |
| `public/flashcards/` | Flashcard maker and study page that exports topics for the X4 Flashcards app |
| `public/dictionary/` | Dictionary pack builder and checker for the X4 Dictionary app (`/VAACHAK/APPS/DICT`) |
| `public/images/` | Sleep screens (800 × 480 one-bit BMP) and flashcard pictures (X4B) from any picture |
| `public/assets/` | Shared ZIP reader/writer, theme toggle and tool-page styles |

Local file conversion runs in the visitor's browser. Wikisource search and EPUB download use Wikimedia/WS-Export. There is no application server code. The Supernote Study gallery uses QA screenshots published by the Supernote repository; see its illustrated user guide.

## Build

Two kinds of files are generated and not committed:

- `public/convert/prepared_txt_wasm.wasm`: `tools/prepared_txt_real_vfnt` compiled to WebAssembly through `tools/prepared_txt_wasm`. The converter page produces the same bytes as the command line generator.
- `public/fonts/noto/`: static Noto Sans Regular faces for Latin, Devanagari, Gujarati, Bengali, Gurmukhi, Odia, Tamil, Telugu, Kannada, Malayalam, Ol Chiki and Meetei Mayek, with their SIL Open Font License and a `FONTS.txt` notice, downloaded from the upstream Noto repository and checked against pinned SHA-256 sums.

```bash
scripts/build_website.sh
```

It needs a Rust toolchain (it adds the `wasm32-unknown-unknown` target) and `curl`. If `wasm-opt` is installed it also shrinks the engine.

## Preview and deploy

```bash
cd website && npx wrangler dev      # preview at http://localhost:8787/
cd website && npx wrangler deploy   # publish to vaachak.org
```

## Converter details

`convert/extract.js` extracts the EPUB text in spine order, with block tags, whitespace and entities handled the way the generator expects. `convert/worker.js` runs the WebAssembly engine off the main thread, and `convert/validate.js` ports the cache validator. The download holds `FCACHE/<BOOKID>/` and, by default, the book renamed to its X4 8.3 name so the Reader matches them.

`convert/phone-epub.js` makes the page's second output, an EPUB for phones: a UTF-8 TXT book becomes a plain EPUB 3 with `dc:language` and `lang`/`xml:lang` set from its dominant script (Devanagari defaults to Hindi; the page lets the reader pick Marathi, Sanskrit and others). Chapters start at heading lines such as `अध्याय 3` or `Chapter 3`, or every 60,000 characters. No fonts are embedded and no letter spacing is set, since phone readers such as Vaachak Leisure shape Indian scripts themselves. `convert/wikisource.js` lets Step 1 find a book on Wikisource instead of a local file: it searches one language's Wikisource through the MediaWiki API (`origin=*`, anonymous) and fetches the chosen work as EPUB 3 from WS-Export, then loads it like a dropped file. If the browser cannot read WS-Export's answer, the page links to the EPUB so it can be downloaded and dropped in by hand.

Tests: `node --test website/tests/*.test.mjs`.

## Flashcards details

`flashcards/x4.js` writes `VAACHAK/APPS/FLASHCRD/TOPICS/INDEX.TXT` and one folder per topic, within the limits the firmware reads (2 KB index, 8 KB per `CARDS.TXT`, larger decks split into numbered topics). Decks whose text the X4 UI font cannot draw, such as any Indian script, are drawn as 480 × 800 one-bit `X4B1` image cards. `flashcards/anki.js` reads Anki `.apkg`/`.colpkg` files with a small built-in SQLite reader; the newest Anki format (`collection.anki21b`) needs a browser with zstd decompression, otherwise export from Anki with "Support older Anki versions".

## Dictionary details

`dictionary/dictpack.js` uppercases each word, groups words by first letter, splits any group over 14 KB by longer prefixes (up to five letters) and then into numbered parts, and writes compact sorted-key JSON shards with `INDEX.TXT` rows `NAME|DATA/NAME.JSN`. Its output is byte-identical to the earlier Python builder (checked on an 80,000-word dictionary). The checker reports missing, oversized, invalid and unlisted shards, and can rebuild `INDEX.TXT` from the shards present.

## Images details

`images/imgconv.js` makes 480 × 800 portrait one-bit pictures (Floyd–Steinberg dithering or a threshold). Sleep screens are stored as 800 × 480 bottom-up BMPs with a black/white palette, turned a quarter turn counterclockwise like the samples in `examples/sd-card/VAACHAK/SLEEP` (decoding and re-encoding those samples gives the same bytes). Flashcard pictures are `X4B1` files, as the flashcards page writes.
