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

Vaachak includes a reader, Wi-Fi transfer, first-boot SD provisioning, custom fonts, dictionary data, flashcards, random sleep images, and an SD-loaded Lua app model. Host-prepared EPUB caches add properly shaped Hindi, Sanskrit, and Gujarati book rendering without running a large Indic shaping engine on the device. The interface uses Atkinson Hyperlegible Next, sized per device, with one consistent e-ink design across Home, Library, Reader, Settings and apps.

**Documentation:** [user guide](USERGUIDE.md) · [development and flashing](docs/DEVELOPMENT.md) · [UI design system](docs/UI_DESIGN.md) · [quality gates](docs/QUALITY_GATES.md) · [architecture](ARCHITECTURE.md) · [scope](SCOPE.md) · [roadmap](ROADMAP.md) · [screenshots](SCREENSHOTS.md) · [security](SECURITY.md) · [contributing](CONTRIBUTING.md)

## Included capabilities

- ESP32-C3 Rust firmware target for Xteink X4.
- SSD1677 display path for the 800 × 480 e-paper panel.
- X4/CrossPoint-compatible partition table.
- Reader with recent books, bookmarks, TXT/EPUB support, cache progress, reader settings, and host-prepared Devanagari/Gujarati EPUB caches.
- Wi-Fi Transfer for SD-card access without removing the card.
- Get books: browse, search and download from Project Gutenberg, Standard Ebooks' new releases, or any OPDS catalog you list on the card.
- First-boot SD setup under `/VAACHAK`.
- SD-loaded Lua apps under `/VAACHAK/APPS`.
- Custom VFN fonts under `/VAACHAK/FONTS`.
- Dictionary prefix shards under `/VAACHAK/APPS/DICT`.
- Flashcards with text and image topics under `/VAACHAK/APPS/FLASHCRD`.
- Random sleep images under `/VAACHAK/SLEEP`.

## Repository documentation

User-facing and release documentation lives in root files (`README.md`, `USERGUIDE.md`, `ARCHITECTURE.md`, `SCOPE.md`, `ROADMAP.md`, `SCREENSHOTS.md`). Developer guides live in [`docs/`](docs/): [development and flashing](docs/DEVELOPMENT.md), the [UI design system](docs/UI_DESIGN.md) and the [quality gates](docs/QUALITY_GATES.md) that CI enforces. Security reporting is in [`SECURITY.md`](SECURITY.md) and contribution rules in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Screenshots

See [`SCREENSHOTS.md`](SCREENSHOTS.md) for reference screenshots of the home dashboard, reader, Hindi and Gujarati EPUB rendering, dictionary, calendar, network setup, system settings, and sleep-image screens. Screenshot images are stored in `screenshots/`.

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
/FCACHE/<BOOKID>/G00000.VFN   # optional, for Gujarati pages
```

First boot seeds missing default files only. User files are preserved.

## Hindi and Gujarati EPUB support

Vaachak supports host-prepared EPUB caches for Devanagari and Gujarati text. This covers Hindi, Sanskrit, Devanagari extensions, Vedic marks, Gujarati, and mixed-script pages. Complex shaping is performed on a computer with Rustybuzz; the X4 loads compact page-local assets from the SD card.

Use static Noto TTF files and the exact FAT 8.3 filename shown by the X4 file browser as `--device-path`. Generate caches directly into the top-level `/FCACHE` directory on the mounted SD card:

```bash
python3 tools/font_prepare/prepare_book.py epub \
  --book "/path/to/book.epub" \
  --device-path GARUDPUR.EPU \
  --latin-font "/path/to/NotoSans-Regular.ttf" \
  --devanagari-font "/path/to/NotoSansDevanagari-Medium.ttf" \
  --out "/Volumes/<SDCARD>/FCACHE" \
  --clean
```

For a Gujarati EPUB, add:

```bash
  --gujarati-font "/path/to/NotoSansGujarati-Regular.ttf"
```

Keep the renamed `.EPU` source book on the SD card and preserve the generated `/FCACHE/<BOOKID>` directory. The cache generator emits FAT 8.3-safe page-local files and cleans macOS AppleDouble sidecars before validation. Full preparation instructions are in [`USERGUIDE.md`](USERGUIDE.md#read-devanagari-and-gujarati-epub-books).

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

Find the USB port:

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

Create the release firmware files with the repository script, then zip the generated folder for an optional GitHub release asset:

```bash
scripts/create_rustfirmware_bin.sh
(cd dist && rm -f vaachak-x4-rustfirmware.zip && zip -r vaachak-x4-rustfirmware.zip vaachak-x4)
```

The version-tag GitHub Actions workflow also builds `rustfirmware.bin`, the ELF file, checksums, flashing notes, `espflash.toml`, and the standard X4 partition files as a downloadable workflow artifact.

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
