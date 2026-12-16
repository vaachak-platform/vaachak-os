# Changelog

Each release's full notes, as published on GitHub, are in [`docs/releases/`](docs/releases/).

## Unreleased

### Firmware
- reTerminal Sticky: touch input from its GT911 panel, used the way CrossPoint uses touch boards: tap rows, cards and tabs, edge swipes for Back, Home and Menu, tap or swipe to turn pages. The X4 button labels and hints are gone from the Sticky, and Settings > Controls lists the touch and side-button controls. The X4 is unchanged.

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
