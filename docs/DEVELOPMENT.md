# Development, testing and flashing

This guide covers building Vaachak OS from source, running the host tests and flashing a device. For using the device, see the [user guide](../USERGUIDE.md).

## Boards

| Board | Chip | Rust target | Feature | Panel (logical) | UI font |
|---|---|---|---|---|---|
| Xteink X4 | ESP32-C3 (RISC-V) | `riscv32imc-unknown-none-elf` | `board-x4` (default) | 480 × 800 portrait / 800 × 480 landscape | Atkinson Hyperlegible Next, compact sizes |
| Seeed reTerminal Sticky | ESP32-S3 (Xtensa) | `xtensa-esp32s3-none-elf` | `board-sticky` | 480 × 800, portrait first | Atkinson Hyperlegible Next, larger sizes |

Both boards build from the same crate, `target-xteink-x4`. Board differences live in `ui/ui_metrics.rs` (`by_board`) and the board feature, not in copied screens.

## Toolchain

- **X4:** stable Rust from `rust-toolchain.toml` (rustfmt, Clippy and the RISC-V target are installed automatically by rustup).
- **Sticky:** the Espressif Xtensa toolchain, pinned to 1.98.1.0 (1.98.0.0 has no Apple silicon build). Rust 1.99 and newer mis-place the literals of esp-hal 1.0's naked `__pre_init` and fail to link (`l32r: literal placed after use`).

```bash
cargo install espup --locked
espup install --targets esp32s3 --toolchain-version 1.98.1.0
. ~/export-esp.sh
```

- **Flashing:** `cargo install espflash --locked`.

## Build

```bash
# X4 firmware
cargo build -p target-xteink-x4 --release --target riscv32imc-unknown-none-elf
scripts/create_rustfirmware_bin.sh          # dist/vaachak-x4/rustfirmware.bin

# reTerminal Sticky firmware
scripts/create_sticky_firmware_bin.sh       # dist/vaachak-sticky/vaachak-sticky.bin
```

`build.rs` rasterises the UI fonts in `target-xteink-x4/assets/fonts-static/atkinson-next` (Regular and SemiBold) into 1-bit bitmaps at build time, so a font change needs only a rebuild.

## Test

Pure logic (titles, book types, reading state records, touch gestures, core models) is tested on the host:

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

## Flash the reTerminal Sticky

The Sticky's USB-C goes through a CH343 serial bridge (`/dev/ttyACM0` or `/dev/ttyUSB0` on Linux).

```bash
# Full image from scripts/create_sticky_firmware_bin.sh or a release
espflash write-bin --chip esp32s3 0x0 dist/vaachak-sticky/vaachak-sticky.bin

# Or flash the ELF directly and watch the log
espflash flash --chip esp32s3 --flash-size 32mb \
  --partition-table partitions/xteink_x4_standard.bin --monitor \
  target/xtensa-esp32s3-none-elf/release/target-xteink-x4
```

## Cut a release

Versions follow `MAJOR.MINOR.PATCH`; tags are `vMAJOR.MINOR.PATCH`. The firmware reads its version from the workspace `Cargo.toml`, and Settings > About shows it.

1. In a pull request:
   - Set `version` under `[workspace.package]` in `Cargo.toml`, then run `cargo check -p target-xteink-x4 --target riscv32imc-unknown-none-elf` so `Cargo.lock` follows.
   - Write `docs/releases/vX.Y.Z.md` (the GitHub release text) and add a section to `CHANGELOG.md`.
   - Update README, the user guide and the roadmap for anything the release changes.
2. Before merging, build both images and try the release on a device:
   ```bash
   scripts/create_rustfirmware_bin.sh
   scripts/create_sticky_firmware_bin.sh
   scripts/flash_x4_release_bin.sh dist/vaachak-x4/rustfirmware.bin /dev/ttyACM0
   ```
   Check boot, Home, opening and resuming a book, Wi-Fi Transfer and Settings > About. Refresh the screenshots with the tour in [`screens.txt`](screens.txt) if the screens changed.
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
   Publishing runs the [release workflow](../.github/workflows/x4-firmware-release.yml), which builds the X4 and Sticky images and attaches them to the release. Check that the assets appear (about 20 minutes) and that `SHA256SUMS.txt` matches.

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
