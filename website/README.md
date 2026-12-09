# vaachak.org website

Static site served by Cloudflare Workers static assets (`wrangler.jsonc`, `public/`).

| Path | What it is |
|------|------------|
| `public/index.html` | Project home page |
| `public/convert/` | EPUB/TXT converter for the X4 in English and eleven Indian scripts (Hindi, Marathi, Sanskrit, Nepali, Konkani, Gujarati, Bengali, Assamese, Punjabi, Odia, Tamil, Telugu, Kannada, Malayalam, Santali, Manipuri) (in-browser replacement for `tools/font_prepare/prepare_book.py`) |
| `public/flashcards/` | Flashcard maker and study page that exports topics for the X4 Flashcards app |
| `public/assets/` | Shared ZIP reader/writer, theme toggle and tool-page styles |

Everything runs in the visitor's browser. Nothing is uploaded and there is no server code.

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
python3 -m http.server 8080 --directory website/public   # preview at http://localhost:8080/
cd website && npx wrangler deploy                          # publish to vaachak.org
```

## Converter details

`convert/extract.js` ports the EPUB text extraction of `prepare_book.py` (spine order, block tags, whitespace and entity handling), so an EPUB gives the same `BOOK.TXT` in both tools. `convert/worker.js` runs the WebAssembly engine off the main thread, and `convert/validate.js` ports the cache validator. The download holds `FCACHE/<BOOKID>/` and, by default, the book renamed to its X4 8.3 name so the Reader matches them.

## Flashcards details

`flashcards/x4.js` writes `VAACHAK/APPS/FLASHCRD/TOPICS/INDEX.TXT` and one folder per topic, within the limits the firmware reads (2 KB index, 8 KB per `CARDS.TXT`, larger decks split into numbered topics). Decks whose text the X4 UI font cannot draw, such as any Indian script, are drawn as 480 × 800 one-bit `X4B1` image cards. `flashcards/anki.js` reads Anki `.apkg`/`.colpkg` files with a small built-in SQLite reader; the newest Anki format (`collection.anki21b`) needs a browser with zstd decompression, otherwise export from Anki with "Support older Anki versions".
