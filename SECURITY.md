# Security policy

Vaachak OS is firmware for personal e-ink readers. It handles your books, reading state, Wi-Fi credentials and files sent over Wi-Fi Transfer. This policy covers the firmware in this repository, its build scripts and its CI.

## Supported versions

Only the latest release and the `main` branch receive security fixes. Older firmware images are not patched; update by flashing the latest release.

## Reporting a vulnerability

Report privately through [GitHub security advisories](https://github.com/vaachak-platform/vaachak-os/security/advisories/new). Do not open a public issue, and do not attach credentials, private books or full SD-card images. Include the board (X4 or Sticky), firmware version or commit, and the smallest steps that reproduce the problem. There is no promised response time, but reports are triaged before feature work.

## Security model

- **Wi-Fi is off unless needed.** The radio starts only for Wi-Fi Transfer, time sync, network status or catalog downloads, and stops when that screen closes.
- **Credentials stay on the device.** Wi-Fi passwords are stored on the SD card under `/VAACHAK` and are never written to logs or sent anywhere except the access point. The password is visible only on the entry screen while you type it.
- **Wi-Fi Transfer is local only.** The transfer server listens on the local network while the Transfer screen is open. Upload paths are checked component by component, and empty, `.` and `..` segments are rejected so files stay inside the SD card.
- **Untrusted input is bounded.** EPUB, TXT, Lua apps, fonts, dictionary shards and sleep images come from the SD card and are treated as untrusted: parsers use fixed-size buffers, bounded reads and explicit error states rather than panics.
- **Lua apps are sandboxed.** SD-loaded Lua apps run in a bounded VM with a small host API. The host API gives them no access to the radio or to flash.
- **No telemetry.** The firmware sends no analytics, crash reports or identifiers.
- **Flashing.** Flash only images you built or downloaded from this repository's releases, and verify the published SHA-256 checksum. Keep a recovery image of the stock firmware.

## Supply chain

- Dependencies are locked in `Cargo.lock`. ESP crates are pinned to exact versions because the toolchain and linker are sensitive to them.
- [cargo-deny](deny.toml) checks every pull request for RustSec advisories, unapproved licenses and unknown sources. Any ignored advisory is listed in `deny.toml` with the reason it does not apply.
- GitHub Actions are pinned to reviewed commit SHAs, run with read-only tokens by default, and never expose secrets to pull requests from forks.
- Dependabot opens weekly updates for Cargo crates and GitHub Actions.
- CodeQL scans the Rust sources and the workflows; SonarCloud tracks code quality and security hotspots.
