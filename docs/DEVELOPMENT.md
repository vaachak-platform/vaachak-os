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
- **Sticky:** the Espressif Xtensa toolchain, pinned to 1.98. Rust 1.99 and newer mis-place the literals of esp-hal 1.0's naked `__pre_init` and fail to link (`l32r: literal placed after use`).

```bash
cargo install espup --locked
espup install --targets esp32s3 --toolchain-version 1.98.0.0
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

Pure logic (titles, book types, reading state records, remote input, core models) is tested on the host:

```bash
cargo test -p vaachak-core -p target-xteink-x4 --target x86_64-unknown-linux-gnu --tests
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
