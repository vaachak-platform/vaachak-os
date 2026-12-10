# Indian-language book preparation

Vaachak X4 keeps complex-script shaping on the host. The firmware renders compact bitmap glyph assets and positioned glyph runs from `/FCACHE/<BOOKID>/`; it does not embed a full Indic shaping engine on the ESP32-C3.

Books are prepared with the converter at [vaachak.org/convert](https://vaachak.org/convert/), for EPUB and UTF-8 TXT books in English and these Indian scripts and languages:

| Script | Languages | Noto font file | Cache prefix | Command-line option |
| --- | --- | --- | --- | --- |
| Latin | English | `NotoSans-Regular.ttf` | `L` | `--latin-font` (always needed) |
| Devanagari | Hindi, Marathi, Sanskrit, Nepali, Konkani, Maithili, Bodo, Dogri, Vedic marks | `NotoSansDevanagari-Regular.ttf` | `D` | `--devanagari-font` |
| Gujarati | Gujarati | `NotoSansGujarati-Regular.ttf` | `G` | `--gujarati-font` |
| Bengali | Bengali, Assamese, Manipuri (Bengali script) | `NotoSansBengali-Regular.ttf` | `B` | `--bengali-font` |
| Gurmukhi | Punjabi | `NotoSansGurmukhi-Regular.ttf` | `U` | `--gurmukhi-font` |
| Odia | Odia | `NotoSansOriya-Regular.ttf` | `O` | `--odia-font` |
| Tamil | Tamil | `NotoSansTamil-Regular.ttf` | `T` | `--tamil-font` |
| Telugu | Telugu | `NotoSansTelugu-Regular.ttf` | `E` | `--telugu-font` |
| Kannada | Kannada | `NotoSansKannada-Regular.ttf` | `K` | `--kannada-font` |
| Malayalam | Malayalam | `NotoSansMalayalam-Regular.ttf` | `M` | `--malayalam-font` |
| Ol Chiki | Santali | `NotoSansOlChiki-Regular.ttf` | `S` | `--olchiki-font` |
| Meetei Mayek | Manipuri (Meitei) | `NotoSansMeeteiMayek-Regular.ttf` | `N` | `--meeteimayek-font` |


The converter is `tools/prepared_txt_real_vfnt` compiled to WebAssembly (`tools/prepared_txt_wasm`), with the EPUB text extraction in JavaScript. It runs in the browser, includes the Noto fonts and uploads nothing. The site source is in `website/`.

## Production cache layout

New caches use `cache_format=2` and deterministic FAT 8.3-safe page-local names:

```text
/FCACHE/<BOOKID>/
  META.TXT
  P00000.VRN
  L00000.VFN    # only when page 0 uses Latin glyphs
  D00000.VFN    # only when page 0 uses Devanagari glyphs
  G00000.VFN    # only when page 0 uses Gujarati glyphs; likewise B U O T E K M S N
  P00001.VRN
  ...
```

Each page loads only its required font assets. A page uses at most three fonts (`MAX_PAGE_FONTS`), so the firmware keeps three font slots whatever the book mixes. This avoids retaining whole-book Indic glyph sets in the X4 heap. During host layout, the generator starts a new page before a shaped cluster would exceed the firmware-safe VRUN glyph-record, VRUN byte, or page-local VFN byte budget. It does not split a shaping cluster merely to satisfy a cache limit. The firmware still accepts older `FONTS.IDX` + `PAGES.IDX` smoke caches for backward compatibility.

## Font prerequisites

Use locally installed or downloaded **static** Google Noto TTF faces:

```text
NotoSans-Regular.ttf
NotoSansDevanagari-Regular.ttf
NotoSansGujarati-Regular.ttf      # only for Gujarati books
NotoSansBengali-Regular.ttf       # and so on: one file per script the book uses (table above)
```

Do not use files named like `NotoSans-VariableFont_wdth,wght.ttf`. The cache raster stage intentionally consumes one static TTF face per script so host preparation is deterministic. Font files are inputs on your computer. They are not committed into this repository.

## Prepare a book

1. Open [vaachak.org/convert](https://vaachak.org/convert/) and drop in the EPUB or TXT book.
2. Check the X4 file name it suggests (an 8.3 name such as `RAMAYAN.EPU`).
3. Select Prepare. The page lists the scripts it found, lays out the pages, and checks the cache against the X4's limits.
4. Download the ZIP and unzip it at the SD card root. It holds `/FCACHE/<BOOKID>/` and the book under the file name the cache was made for. Keep both as they are, because the book ID comes from that path.

Settings on the page change the font sizes, line height and page size, and accept your own static TTF for any script.

## Command line for TXT books

The same generator runs as a Rust command for UTF-8 TXT books. Pass one font for each script the book uses (option names are in the table above) and the exact path the X4 shows for the book:

```bash
cargo run --release --manifest-path tools/prepared_txt_real_vfnt/Cargo.toml -- \
  --book /path/to/BOOK.TXT \
  --device-path BOOK.TXT \
  --latin-font /path/to/NotoSans-Regular.ttf \
  --devanagari-font /path/to/NotoSansDevanagari-Regular.ttf \
  --tamil-font /path/to/NotoSansTamil-Regular.ttf \
  --out /tmp/FCACHE
```

Optional: `--title`, `--<script>-size`, `--line-height`, `--page-width`, `--page-height`, `--margin-x`, `--margin-y`. It prints the book ID and per-script page counts, and writes `/tmp/FCACHE/<BOOKID>/`. Copy that folder to `/FCACHE/<BOOKID>/` on the SD card and keep the book at the exact `--device-path`.

## Repository validation

```bash
scripts/validate_prepared_indic_epub_support.sh /path/to/BOOK1.TXT /path/to/BOOK2.TXT
```

The script runs the generator's tests, checks the cache contract shared with the firmware, and builds a cache for each UTF-8 TXT book given, with the Noto fonts from `website/public/fonts/noto` (run `scripts/build_website.sh` first) or `$NOTO_FONTS_DIR`. Use the standard root firmware build commands for the target build.
