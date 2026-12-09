# Indic EPUB and TXT Font Preparation

Vaachak X4 keeps complex-script shaping on the host. The firmware renders compact bitmap glyph assets and positioned glyph runs from `/FCACHE/<BOOKID>/`; it does not embed a full Indic shaping engine on the ESP32-C3.

Use this tool for UTF-8 TXT and EPUB books in English and these Indian scripts and languages:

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


No Python or Rust needed: the same generator runs in the browser at [vaachak.org/convert](https://vaachak.org/convert/). It is `tools/prepared_txt_real_vfnt` compiled to WebAssembly (`tools/prepared_txt_wasm`), with the EPUB text extraction ported to JavaScript, so it writes the same cache files byte for byte. The site source is in `website/`.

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

## Audit a book

Audit script coverage without building a cache:

```bash
python3 tools/font_prepare/prepare_book.py audit \
  --book /path/to/BOOK.EPUB
```

## Prepare a Devanagari EPUB

Use the exact 8.3 filename shown by the X4 browser as `--device-path`:

```bash
python3 tools/font_prepare/prepare_book.py epub \
  --book /path/to/BOOK.EPUB \
  --device-path GARUDPUR.EPU \
  --fonts-dir /path/to/noto-font-folder \
  --out /tmp/FCACHE \
  --clean
```

## Prepare a Gujarati, Bengali, Tamil or other Indian-language EPUB

The same command detects every script in the table and requires its Noto file under `--fonts-dir` (for example `NotoSansGujarati-Regular.ttf` for Gujarati, `NotoSansTamil-Regular.ttf` for Tamil). An explicit path also works:

```bash
python3 tools/font_prepare/prepare_book.py epub \
  --book /path/to/GUJARATI.EPUB \
  --device-path RAMAYAN.EPU \
  --latin-font /path/to/NotoSans-Regular.ttf \
  --devanagari-font /path/to/NotoSansDevanagari-Regular.ttf \
  --gujarati-font /path/to/NotoSansGujarati-Regular.ttf \
  --out /tmp/FCACHE
```

## Prepare UTF-8 TXT

```bash
python3 tools/font_prepare/prepare_book.py txt \
  --book /path/to/BOOK.TXT \
  --device-path BOOK.TXT \
  --fonts-dir /path/to/noto-font-folder \
  --out /tmp/FCACHE
```

## Validate a generated cache

```bash
python3 tools/font_prepare/prepare_book.py validate \
  --cache /tmp/FCACHE/<BOOKID> \
  --device-path GARUDPUR.EPU
```

The validator checks metadata, FAT 8.3 filenames, page limits, page-local font limits, VRUN font slots, and every referenced glyph.

When caches are written directly to a FAT-formatted SD card on macOS, Finder or the filesystem may create AppleDouble `._*` files and `.DS_Store`. The preparation and validation commands remove these host-only metadata files automatically before inspecting the cache. They are not Reader assets.

## Troubleshoot generation failures

The wrapper streams Cargo and generator output while retaining the same text for post-generation metadata parsing. If preparation fails, it preserves the extracted EPUB `BOOK.TXT` work directory and prints its path. A cache generator success is followed automatically by page-local cache validation.

## Copy to SD

Copy the generated directory to:

```text
/FCACHE/<BOOKID>/
```

Keep the original `.EPU`, `.EPUB`, or `.TXT` file at the exact `--device-path` used during preparation. The preparation command prints the computed `<BOOKID>` and an upload summary.

## Repository validation

```bash
scripts/validate_prepared_indic_epub_support.sh \
  /path/to/DEVANAGARI.EPUB \
  /path/to/GUJARATI.EPUB
```

When Cargo is installed, the script also runs host-shaper unit tests. Use the standard root firmware build commands for the target build.
