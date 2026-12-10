# Vaachak OS (वाचक) for Xteink X4 and reTerminal Sticky

[![CI](https://github.com/vaachak-platform/vaachak-os/actions/workflows/ci.yml/badge.svg)](https://github.com/vaachak-platform/vaachak-os/actions/workflows/ci.yml)
[![Lint & Static Analysis](https://github.com/vaachak-platform/vaachak-os/actions/workflows/lint.yml/badge.svg)](https://github.com/vaachak-platform/vaachak-os/actions/workflows/lint.yml)
[![Quality Gate Status](https://sonarcloud.io/api/project_badges/measure?project=vaachak-platform_vaachak-os&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=vaachak-platform_vaachak-os)
[![CodeQL Security Scan](https://github.com/vaachak-platform/vaachak-os/actions/workflows/codeql.yml/badge.svg)](https://github.com/vaachak-platform/vaachak-os/actions/workflows/codeql.yml)
[![Dependency Security Scan](https://github.com/vaachak-platform/vaachak-os/actions/workflows/security-scan.yml/badge.svg)](https://github.com/vaachak-platform/vaachak-os/actions/workflows/security-scan.yml)
[![Releases](https://img.shields.io/github/v/release/vaachak-platform/vaachak-os?label=Releases)](https://github.com/vaachak-platform/vaachak-os/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Language: Rust no_std](https://img.shields.io/badge/Rust-no__std-orange.svg)](https://docs.rust-embedded.org/book/)
[![Hardware: Xteink X4 · Sticky](https://img.shields.io/badge/Hardware-Xteink_X4_·_reTerminal_Sticky-black.svg)](docs/DEVELOPMENT.md)
[![Target: E-Ink](https://img.shields.io/badge/Optimized_for-E--Ink-black.svg)](docs/UI_DESIGN.md)

Vaachak OS is open Rust firmware for small e-ink readers. It runs on the Xteink X4 (ESP32-C3, 800 × 480) and builds for the Seeed reTerminal Sticky (ESP32-S3). It is part of the Vaachak platform alongside [Leisure Vaachak](https://github.com/vaachak-platform/vaachak-mobile) for Android and [Vaachak Study](https://github.com/vaachak-platform/vaachak-study).

Vaachak includes a reader, Wi-Fi transfer, first-boot SD provisioning, custom fonts, dictionary data, flashcards, random sleep images, and an SD-loaded Lua app model. Host-prepared EPUB caches add properly shaped books in Indian languages (Hindi, Marathi, Sanskrit, Nepali, Konkani, Gujarati, Bengali, Assamese, Punjabi, Odia, Tamil, Telugu, Kannada, Malayalam, Santali and Manipuri) without running a large Indic shaping engine on the device. The interface uses Atkinson Hyperlegible Next, sized per device, with one consistent e-ink design across Home, Library, Reader, Settings and apps.

**Latest release:** [Vaachak OS 2.0.0](https://github.com/vaachak-platform/vaachak-os/releases/tag/v2.0.0): a new interface, Get books, nineteen Indian languages, spaced-repetition flashcards, StarDict dictionaries and screenshots. See the [release notes](docs/releases/v2.0.0.md) and the [changelog](CHANGELOG.md).

**Documentation:** [user guide](USERGUIDE.md) · [development and flashing](docs/DEVELOPMENT.md) · [UI design system](docs/UI_DESIGN.md) · [quality gates](docs/QUALITY_GATES.md) · [architecture](ARCHITECTURE.md) · [scope](SCOPE.md) · [roadmap](ROADMAP.md) · [screenshots](SCREENSHOTS.md) · [changelog](CHANGELOG.md) · [security](SECURITY.md) · [contributing](CONTRIBUTING.md)

## Included capabilities

- ESP32-C3 Rust firmware target for Xteink X4, and an ESP32-S3 build for the Seeed reTerminal Sticky.
- SSD1677 display path for the 800 × 480 e-paper panel.
- X4/CrossPoint-compatible partition table.
- Reader with recent books, bookmarks, TXT/EPUB support, cache progress, reader settings, and host-prepared EPUB caches for English and eleven Indian scripts.
- Wi-Fi Transfer for SD-card access without removing the card.
- Get books: browse, search and download from Project Gutenberg, Standard Ebooks' new releases, or any OPDS catalog you list on the card.
- First-boot SD setup under `/VAACHAK`.
- SD-loaded Lua apps under `/VAACHAK/APPS`.
- Custom VFN fonts under `/VAACHAK/FONTS`.
- Dictionary: StarDict dictionaries (`.ifo`, `.idx`, `.dict` or `.dict.dz`) copied to `/dictionaries`, or prefix shards under `/VAACHAK/APPS/DICT`.
- Flashcards with text and image topics under `/VAACHAK/APPS/FLASHCRD`, Anki exports read as `CARDS.TSV`, and SM-2 spaced repetition with progress saved per topic.
- Random sleep images under `/VAACHAK/SLEEP`.
- Screenshots: hold Power and press Down to save the screen as a BMP, or script a tour of the screens over USB.
- Browser tools at [vaachak.org](https://vaachak.org/) to prepare books, flashcard decks, dictionary packs and sleep images, with nothing to install.

## Repository documentation

User-facing and release documentation lives in root files (`README.md`, `USERGUIDE.md`, `ARCHITECTURE.md`, `SCOPE.md`, `ROADMAP.md`, `SCREENSHOTS.md`). Developer guides live in [`docs/`](docs/): [development and flashing](docs/DEVELOPMENT.md), the [UI design system](docs/UI_DESIGN.md) and the [quality gates](docs/QUALITY_GATES.md) that CI enforces. Security reporting is in [`SECURITY.md`](SECURITY.md) and contribution rules in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Screenshots

See [`SCREENSHOTS.md`](SCREENSHOTS.md) for reference screenshots of the home dashboard, reader, Hindi and Gujarati EPUB rendering, dictionary, calendar, network setup, system settings, and sleep-image screens. Screenshot images are stored in `screenshots/`. To capture a fresh set from a device, run the screenshot tour in [`docs/screens.txt`](docs/screens.txt) (see [Take screenshots](USERGUIDE.md#take-screenshots)).

## SD-card layout

Vaachak creates and uses this SD-card root:

```text
/VAACHAK
/VAACHAK/APPS
/VAACHAK/FONTS
/VAACHAK/SLEEP
/VAACHAK/CACHE
/VAACHAK/STATE
/VAACHAK/SETTINGS.TXT
/VAACHAK/TIME.TXT

/FCACHE                 # host-prepared EPUB caches; separate from /VAACHAK
/FCACHE/<BOOKID>/META.TXT
/FCACHE/<BOOKID>/P00000.VRN
/FCACHE/<BOOKID>/L00000.VFN
/FCACHE/<BOOKID>/D00000.VFN
/FCACHE/<BOOKID>/G00000.VFN   # optional, one per script on the page: G B U O T E K M S N (see below)
```

First boot seeds missing default files only. User files are preserved.

## Indian-language EPUB support

Vaachak supports host-prepared EPUB and TXT caches for English and eleven Indian scripts, including mixed-script pages:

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

Complex shaping is performed on a computer with Rustybuzz; the X4 loads compact page-local assets from the SD card. A page can use up to three scripts (for example English, Hindi and Sanskrit); the generator starts a new page before a fourth would be needed, so the reader's memory use does not grow with the number of languages.

Prepare a book with the converter at [vaachak.org/convert](https://vaachak.org/convert/). It runs in your browser and includes all the fonts: drop in an EPUB or TXT, then unzip the download at the SD card root. The ZIP holds `/FCACHE/<BOOKID>/` and the book renamed to the 8.3 name the cache was made for, so keep both as they are.

The converter is the Rust generator in `tools/prepared_txt_real_vfnt`, compiled to WebAssembly. For a UTF-8 TXT book it also runs on the command line, with one `--<script>-font` option from the table for each script the book uses:

```bash
cargo run --release --manifest-path tools/prepared_txt_real_vfnt/Cargo.toml -- \
  --book /path/to/BOOK.TXT \
  --device-path BOOK.TXT \
  --latin-font /path/to/NotoSans-Regular.ttf \
  --devanagari-font /path/to/NotoSansDevanagari-Regular.ttf \
  --out "/Volumes/<SDCARD>/FCACHE"
```
 Full preparation instructions are in [`USERGUIDE.md`](USERGUIDE.md#read-books-in-indian-languages).

Validated device screenshots:

- [Gujarati Ramayana EPUB](screenshots/epub-gujarati-ramayana.jpg)
- [Hindi Bhagavat Mahapuran EPUB](screenshots/epub-hindi-bhagavat.jpg)
- [Hindi/Sanskrit Garud Purana EPUB](screenshots/epub-hindi-garud-purana.jpg)

## Build latest firmware

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for the full setup, host tests and the reTerminal Sticky build. Install Rust and the X4 target, then build:

```bash
rustup target add riscv32imc-unknown-none-elf
cargo install espflash --locked
cargo fmt --all
cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
```

Create the release firmware file:

```bash
scripts/create_rustfirmware_bin.sh
```

The output is:

```text
dist/vaachak-x4/rustfirmware.bin
```

## Flashing

To install a release without building, download `rustfirmware.bin` from the [latest release](https://github.com/vaachak-platform/vaachak-os/releases/latest) and write it with `espflash write-bin --chip esp32c3 0x0 rustfirmware.bin`. The [user guide](USERGUIDE.md#install-a-release) has the details, including the reTerminal Sticky.

To flash a build from this repository, find the USB port:

```bash
ls /dev/ttyACM* 2>/dev/null || true
```

First install / full deploy:

```bash
scripts/flash_x4_release_bin.sh dist/vaachak-x4/rustfirmware.bin /dev/ttyACM0
```

Normal later app-only updates:

```bash
scripts/flash_x4_vaachak_app0.sh /dev/ttyACM0
```

## Release bundle

Each GitHub release carries the X4 image (`rustfirmware.bin`, `vaachak-x4.elf`, the partition table and `SHA256SUMS.txt`) and the reTerminal Sticky image (`vaachak-sticky.bin`, `vaachak-sticky.elf` and `SHA256SUMS-sticky.txt`). The [release workflow](.github/workflows/x4-firmware-release.yml) builds them on a `v*` tag and attaches them when the release is published. The same files can be built locally:

```bash
scripts/create_rustfirmware_bin.sh      # dist/vaachak-x4/
scripts/create_sticky_firmware_bin.sh   # dist/vaachak-sticky/
```

How to cut a release is in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#cut-a-release). Release notes live in [`docs/releases/`](docs/releases/) and a summary of every release is in [`CHANGELOG.md`](CHANGELOG.md).

## Developer references and inspirations

Vaachak is inspired by or informed by:

- pulp-os: minimal Xteink X4 Rust firmware lineage.
- Biscuit: simple e-reader product flow and dashboard ideas.
- CrossInk: compact e-ink UI patterns for headers, rows, tabs, and footer-safe screens.
- CrossPoint Reader: Xteink-compatible firmware and partition-layout awareness.
- Lua-reader experiments such as CrossLuaReader-style SD apps, bounded host APIs, and data-driven app folders.

## Quality and security

Every pull request runs the [CI](.github/workflows/ci.yml) build for both boards and host tests, [lint](.github/workflows/lint.yml) (rustfmt and Clippy), [SonarCloud](.github/workflows/sonar.yml) analysis with Clippy findings and host-test coverage, [CodeQL](.github/workflows/codeql.yml) for Rust and workflows, and a [dependency scan](.github/workflows/security-scan.yml) with cargo-deny (RustSec advisories, licenses and sources). Dependabot keeps Cargo crates and actions current. See [quality gates](docs/QUALITY_GATES.md).

## License

MIT. See [LICENSE](LICENSE). Bundled fonts keep their own licenses (Atkinson Hyperlegible Next is under the SIL Open Font License).

Vaachak is not official Xteink or Seeed firmware. Flashing custom firmware can fail on unsupported devices. Keep recovery options available.
