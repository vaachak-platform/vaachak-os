# Development, testing and flashing

This guide covers building Vaachak OS from source, running the host tests and flashing a device. For using the device, see the [user guide](../USERGUIDE.md).

## Board

| Board | Chip | Rust target | Feature | Panel (logical) | UI font |
|---|---|---|---|---|---|
| Xteink X4 | ESP32-C3 (RISC-V) | `riscv32imc-unknown-none-elf` | `board-x4` (default) | 480 × 800 portrait / 800 × 480 landscape | Atkinson Hyperlegible Next |

The firmware crate is `target-xteink-x4`.

## Toolchain

- **X4:** stable Rust from `rust-toolchain.toml` (rustfmt, Clippy and the RISC-V target are installed automatically by rustup).
- **Flashing:** `cargo install espflash --locked`.

## Build

```bash
# X4 firmware
cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
scripts/create_rustfirmware_bin.sh          # dist/vaachak-x4/rustfirmware.bin
```

`build.rs` rasterises the UI fonts in `target-xteink-x4/assets/fonts-static/atkinson-next` (Regular and SemiBold) into 1-bit bitmaps at build time, so a font change needs only a rebuild.

## Test

Pure logic (titles, book types, reading state records, core models) is tested on the host:

```bash
# the host's own target: x86_64-unknown-linux-gnu, aarch64-apple-darwin, ...
cargo test -p vaachak-core -p target-xteink-x4 --target "$(rustc -vV | sed -n 's/host: //p')" --tests
```

Screens are checked on the device. Attach photos of every changed screen to the pull request.

## Lint and checks

```bash
cargo fmt --all --check
cargo clippy -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
scripts/check_repo_hygiene.sh
scripts/validate_x4_standard_partition_table_compatibility.sh
cargo deny check            # needs cargo-deny; CI runs it on every pull request
```

## Flash the X4

Connect the X4 over USB-C and find its port (`/dev/ttyACM0` on Linux, `/dev/cu.usbmodem*` on macOS; wake the device first if no port appears).

```bash
# First install, or when coming from other firmware with a different partition table
scripts/flash_x4_release_bin.sh dist/vaachak-x4/rustfirmware.bin /dev/ttyACM0

# Later updates: app partition only, keeps the SD card and settings
scripts/flash_x4_vaachak_app0.sh /dev/ttyACM0
```

The partition table is the standard X4 / CrossPoint layout, so moving from CrossPoint-compatible firmware needs only the app flash.

## Cut a release

Versions follow `MAJOR.MINOR.PATCH`; tags are `vMAJOR.MINOR.PATCH`. The firmware reads its version from the workspace `Cargo.toml`, and Settings > About shows it.

1. In a pull request:
   - Set `version` under `[workspace.package]` in `Cargo.toml`, then run `cargo check -p target-xteink-x4 --target riscv32imc-unknown-none-elf` so `Cargo.lock` follows.
   - Write `docs/releases/vX.Y.Z.md` (the GitHub release text) and add a section to `CHANGELOG.md`.
   - Update README, the user guide and the roadmap for anything the release changes.
2. Before merging, build the image and try the release on a device:
   ```bash
   scripts/create_rustfirmware_bin.sh
   scripts/flash_x4_release_bin.sh dist/vaachak-x4/rustfirmware.bin /dev/ttyACM0
   ```
   Check boot, Home, opening and resuming a book, Wi-Fi Transfer and Settings > About. Refresh the screenshots over USB if the screens changed: `tools/x4_screenshot.py ping`, then `tools/x4_screenshot.py run docs/screens.txt --out screenshots/release` (add `--dry-run` to validate the script without a device). See [Take screenshots](../USERGUIDE.md#take-screenshots).
3. After the pull request is merged, tag `main` with an annotated (or signed) tag and push it:
   ```bash
   git checkout main && git pull
   git tag -a vX.Y.Z -m "Vaachak OS vX.Y.Z"      # or: git tag -s ...
   git push origin vX.Y.Z
   ```
4. Publish the release from the notes file:
   ```bash
   gh release create vX.Y.Z --title "Vaachak OS vX.Y.Z" --notes-file docs/releases/vX.Y.Z.md --verify-tag
   ```
   Publishing runs the [release workflow](../.github/workflows/x4-firmware-release.yml), which builds the X4 image and attaches it to the release. Check that the assets appear and that `SHA256SUMS.txt` matches.

## SD card

Books can stay anywhere on the card. Vaachak keeps its own files under `/VAACHAK` (state, fonts, apps, sleep images, dictionary). On first boot it creates the folders it needs. See the SD-card layout in the [README](../README.md#sd-card-layout).

## Project layout

| Path | What it holds |
|---|---|
| `target-xteink-x4/src/vaachak_x4/apps` | Home, app manager and app screens |
| `target-xteink-x4/src/vaachak_x4/x4_apps/apps` | Library, Reader, Settings and shared widgets (footer, quick menu) |
| `target-xteink-x4/src/vaachak_x4/ui` | Shared chrome: header, tabs, rows, page shell, metrics |
| `target-xteink-x4/src/vaachak_x4/network` | Wi-Fi setup, Transfer, time sync |
| `target-xteink-x4/src/vaachak_x4/lua` | SD-loaded Lua apps and their bridges |
| `core`, `hal-xteink-x4`, `support` | Shared models, hardware layer, Lua VM |
| `vendor` | Reference material only; do not add product code |
