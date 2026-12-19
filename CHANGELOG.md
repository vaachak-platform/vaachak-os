# Changelog

Each release's full notes, as published on GitHub, are in [`docs/releases/`](docs/releases/).

## Unreleased

### Firmware
- Fixed: opening a book froze the X4 (stack overflow panic in the reader). The first RAM heap is 16 KB smaller, which gives the main stack about 72 KB instead of 56 KB.

### Tools
- New 2.0.0 screenshots from the USB tour in `screenshots/release/`, and `SCREENSHOTS.md` rebuilt around them.
- `tools/x4_screenshot.py`: `ping` and `ports` commands, `run --dry-run` to validate a tour without a device, `run --from SHOT` to resume, automatic retry of damaged USB shots, and an `INDEX.md` listing each run's files. Screenshot tours print each step as they run, `--from` replays the button presses from Home (opening the port restarts the X4), and `--leave-lines` skips the serial line control. The tour in `docs/screens.txt` counts down from the top of each list, because the Productivity, Tools, Games and Settings lists go back to their first row after Back, which had repeated screens. Screenshot tours now fail on a bad line before touching the device. The tool waits for the X4 to finish restarting when the port is opened, reopens the port if it re-enumerates, and lists macOS ports once.

### vaachak.org tools
- The converter makes XTC books for the reTerminal Sticky (Vaachak for the Sticky): the same engine shapes the text, every page is drawn at 480 × 800, and the Sticky's reader opens the `.xtc` file. Indian scripts show correctly on the Sticky this way.
- The engine has an opt-in `word-wrap` option that breaks lines between words. The XTC output uses it; X4 caches are unchanged.

### Removed
- The reTerminal Sticky build, its touch input and its board switches. Vaachak for the Sticky now lives in [vaachak-sticky](https://github.com/vaachak-platform/vaachak-sticky); this repository builds for the Xteink X4 only. The X4 firmware is unchanged.

## 2.0.0 (2026-12-10)

[Release notes](docs/releases/v2.0.0.md) · [compare with 1.0.0](https://github.com/vaachak-platform/vaachak-os/compare/v1.0.0...v2.0.0)

### Firmware
- New interface: Atkinson Hyperlegible Next, a new Home with a Continue reading card and six tiles, two-line list rows, real book titles and plain-language messages (#1).
- reTerminal Sticky (ESP32-S3) board support with larger interface sizes (#1).
- Wi-Fi Transfer duplicate check (`/v2/dupe`, `/v2/cmp`) (#1).
- Get books: Project Gutenberg, Standard Ebooks and user-listed OPDS 1/2 catalogs over HTTPS (TLS 1.3), with sign-in and a Catalogs tab in Wi-Fi Transfer (#5).
- Library newest first, with books the X4 adds itself on top (`/VAACHAK/ADDED.TXT`), and Recent filled from reading positions (#5).
- Screenshots: Power + Down saves a BMP, USB commands for scripted screenshots, Screenshots tab in Wi-Fi Transfer (#6). The quick menu now opens when Power is released.
- Reader: prepared books in English and eleven Indian scripts, up to three per page (#8).
- Flashcards: Anki `CARDS.TSV` topics and SM-2 spaced repetition with per-topic `PROGRESS.TXT` (#9).
- Dictionary: StarDict dictionaries from `/dictionaries`, X4 only (#12).
- Settings > About and the boot console show the firmware version.

### vaachak.org tools
- EPUB and TXT converter for the X4 Reader, running in the browser (#7, #8), with Wikisource search and an EPUB for phones output (#13, #14).
- Flashcards page: deck editor, Anki import and X4 export, including image cards for every script (#7, #8, #9).
- Dictionary pack and Images (sleep screens and picture flashcards) pages (#11).
- The Python book, dictionary and image scripts are removed (#11). `tools/x4_screenshot.py` stays.

### Build and release
- The release workflow builds the X4 and Sticky images and attaches them to the published GitHub release.
- Workspace version set to 2.0.0.

## 1.0.0 (2026-05-13)

First release for the Xteink X4: Home dashboard, Reader, Files, Bookmarks, Settings, Network, Dictionary, Calendar, Panchang, Mantra, Games and System screens; footer-safe reader layout; X4-compatible firmware release workflow. Flashcards app added after the release (2026-05-22).
