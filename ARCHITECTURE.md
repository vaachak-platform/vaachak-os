# Vaachak Architecture

## Product model

Vaachak targets the Xteink X4 as a reader-first firmware. The home screen uses a simple category launcher, while internal screens use compact e-ink-friendly chrome with safe header/body/footer regions.

## Crates and runtime paths

```text
core/                 format-neutral models and contracts
hal-xteink-x4/        X4-facing hardware seams
target-xteink-x4/     production X4 firmware target
support/vaachak-lua-vm optional hostable Lua VM bridge
```

Active firmware behavior belongs under:

```text
target-xteink-x4/src/vaachak_x4/**
```

`vendor/pulp-os` may remain for reference or comparison. New product behavior should not be added there.

## Hardware target

```text
MCU:        ESP32-C3
Display:    4.26 inch 800 × 480 e-paper panel
Controller: SSD1677
Flash:      16 MB
Storage:    microSD on shared SPI bus
Input:      X4 hardware buttons
```

## Partition policy

Vaachak preserves the X4/CrossPoint-compatible layout:

```text
nvs       0x009000  0x005000
otadata   0x00e000  0x002000
app0      0x010000  0x640000
app1      0x650000  0x640000
spiffs    0xc90000  0x360000
coredump  0xff0000  0x010000
```

The release scripts and CI validators should protect this layout.

## First-boot SD provisioning

On boot, Vaachak calls the SD provisioning path after the SD card is available. Provisioning creates missing folders and files under `/VAACHAK` and does not overwrite normal user data.

Required roots:

```text
/VAACHAK
/VAACHAK/APPS
/VAACHAK/FONTS
/VAACHAK/SLEEP
/VAACHAK/CACHE
/VAACHAK/STATE
```

The firmware embeds small starter payloads for default apps, fonts, dictionary shards, flashcard demos, and sleep images using `include_bytes!` from `examples/sd-card/VAACHAK/**`.

## Lua app architecture

Lua apps are optional SD-loaded apps. Each app has an 8.3-safe folder under:

```text
/VAACHAK/APPS/<APPID>
```

Typical layout:

```text
/VAACHAK/APPS/MYAPP/APP.TOM
/VAACHAK/APPS/MYAPP/MAIN.LUA
/VAACHAK/APPS/MYAPP/DATA.TXT
```

`APP.TOM` describes the app. `MAIN.LUA` is the app entry file. App data should stay inside that app folder. Native firmware features remain native unless intentionally exposed through the bounded Lua host API.

## Custom font architecture

Custom fonts live under:

```text
/VAACHAK/FONTS
```

The font folder contains VFN files plus a manifest:

```text
/VAACHAK/FONTS/MANIFEST.TXT
/VAACHAK/FONTS/INTER14.VFN
/VAACHAK/FONTS/LEXEND18.VFN
```

Book fonts and UI fonts are separate. Reader/book font settings should not change OS chrome unless the user explicitly selects an SD UI font profile.

## Prepared Indic reader cache

Indic shaping stays off the device. The converter at vaachak.org/convert (`website/public/convert/`) extracts ordered EPUB spine text in JavaScript and runs the Rustybuzz/fontdue generator `tools/prepared_txt_real_vfnt`, compiled to WebAssembly (`tools/prepared_txt_wasm`). The same generator runs as a command-line tool for TXT books. It supports Latin and eleven Indian scripts, with at most three fonts per page. The X4 bridge in `reader/prepared_txt.rs` renders compact page-local assets from:

```text
/FCACHE/<BOOKID>/META.TXT
/FCACHE/<BOOKID>/P00000.VRN
/FCACHE/<BOOKID>/L00000.VFN
/FCACHE/<BOOKID>/D00000.VFN
/FCACHE/<BOOKID>/G00000.VFN   # optional, one per script: G B U O T E K M S N
```

`cache_format=2` uses deterministic FAT 8.3-safe base36 page names and loads only the active page's script assets. This keeps whole-book Indic glyph inventories out of the ESP32-C3 heap. The bridge still accepts older global-font `FONTS.IDX` + `PAGES.IDX` caches for compatibility. Reader/book fonts remain isolated from OS chrome fonts.

## Dictionary architecture

### StarDict

When `/.dictionaries` or `/dictionaries` holds dictionary folders, the Dictionary app reads them instead of its own pack (`apps/stardict_lookup.rs` for the SD side, `lua/stardict.rs` for the format, host-tested in `tests/stardict_host_tests.rs`). The folders are listed with long file names, and each file is opened by its 8.3 alias.

- The `.idx` is sorted the StarDict way (ASCII case-insensitive, then exact). The first lookup reads it once and keeps a quick index: the first word and idx offset of every block of entries, with at most 1,024 blocks, saved as `VAACHAK.QIX` beside the dictionary and rebuilt when the `.idx` size changes. A lookup binary searches the quick index, then reads one block of the idx.
- A `.dict.dz` is dictzip: the chunk table in its gzip header gives where each chunk starts, and the reader inflates from the chunk holding the entry through a 32 KB window, crossing chunks when the entry does.
- StarDict reading is built only for the X4 (`STARDICT_ENABLED`). The reTerminal Sticky image is at the edge of its 4 MB flash code window, so its Dictionary app keeps to the Vaachak pack.
- Definitions are cut at 12 KB, turned into text by type (`sametypesequence` or per-field types; HTML, XDXF and Pango tags stripped, entities decoded) and wrapped to the screen.

### Vaachak dictionary pack

The dictionary app uses a small prefix-shard model so the X4 does not need to load one large JSON file.

```text
/VAACHAK/APPS/DICT/APP.TOM
/VAACHAK/APPS/DICT/MAIN.LUA
/VAACHAK/APPS/DICT/INDEX.TXT
/VAACHAK/APPS/DICT/DICT.JSN
/VAACHAK/APPS/DICT/DATA/A.JSN
/VAACHAK/APPS/DICT/DATA/B.JSN
...
```

`INDEX.TXT` maps prefixes to shard files. `DICT.JSN` is a compact fallback. Shards use uppercase lookup keys and compact JSON entries.

## Flashcards architecture

Flashcards are topic-based. The app opens a topic list first. A topic declares whether it is text-based or image-based.

```text
/VAACHAK/APPS/FLASHCRD/APP.TOM
/VAACHAK/APPS/FLASHCRD/MAIN.LUA
/VAACHAK/APPS/FLASHCRD/TOPICS/INDEX.TXT
/VAACHAK/APPS/FLASHCRD/TOPICS/TEXTDEMO/CARDS.TXT
/VAACHAK/APPS/FLASHCRD/TOPICS/IMGDEMO/CARDS.TXT
/VAACHAK/APPS/FLASHCRD/TOPICS/IMGDEMO/IMG/*.X4B
```

Text topics store front/back text in `CARDS.TXT`. Image topics reference `.X4B` image cards converted for the X4 display.

## Sleep image architecture

Sleep images live under:

```text
/VAACHAK/SLEEP
```

Sleep images are always selected randomly from:

```text
SLEEP.BMP
SLEEP00.BMP
SLEEP01.BMP ... SLEEP32.BMP
```

Images must be 800 × 480, 1-bit monochrome, uncompressed BMP files.

## Release artifact architecture

The source build emits an ELF. Release scripts create:

```text
dist/vaachak-x4/rustfirmware.bin
dist/vaachak-x4/README-RUSTFIRMWARE.txt
dist/vaachak-x4/SHA256SUMS.txt
dist/vaachak-x4/sd-card/VAACHAK/SLEEP/*
```

`rustfirmware.bin` is the main firmware image. The SD-card pack is included for manual recovery or copying, but the firmware also seeds sleep images on boot when missing.


## Documentation architecture

Release documentation is intentionally kept in root-level Markdown files: `README.md`, `ARCHITECTURE.md`, `USERGUIDE.md`, `SCOPE.md`, `ROADMAP.md`, and `SCREENSHOTS.md`. The repository does not use a `docs/` directory for the first release because CI hygiene checks keep the release guidance consolidated and visible.
