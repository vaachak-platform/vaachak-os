#!/usr/bin/env bash
# Build the Vaachak firmware for the Seeed reTerminal Sticky (ESP32-S3).
#
# Needs the Espressif Rust toolchain for Xtensa, installed with espup:
#   cargo install espup --locked && espup install --toolchain-version 1.98.0.0 && . ~/export-esp.sh
#
# Output: dist/vaachak-sticky/vaachak-sticky.bin (+ ELF and checksums)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TARGET="xtensa-esp32s3-none-elf"
PACKAGE="target-xteink-x4"
CHIP="esp32s3"
DIST="${DIST:-dist/vaachak-sticky}"
ELF="target/${TARGET}/release/${PACKAGE}"
OUT_BIN="${DIST}/vaachak-sticky.bin"

# The Sticky's ESP32-S3R8 carries octal PSRAM. This esp-hal option is only
# valid for the S3, so it is set here and not in .cargo/config.toml.
export ESP_HAL_CONFIG_PSRAM_MODE=octal

mkdir -p "$DIST"

./scripts/validate_x4_standard_partition_table_compatibility.sh
cargo +esp build -p "$PACKAGE" --release \
  --target "$TARGET" \
  --no-default-features --features board-sticky \
  -Zbuild-std=core,alloc

if [ ! -f "$ELF" ]; then
  echo "expected firmware ELF not found: $ELF" >&2
  exit 1
fi

cp -f "$ELF" "${DIST}/vaachak-sticky.elf"
cp -f partitions/xteink_x4_standard.csv "${DIST}/partitions.csv"
cp -f partitions/xteink_x4_standard.bin "${DIST}/partitions.bin"

if command -v espflash >/dev/null 2>&1; then
  espflash save-image --chip "$CHIP" --merge \
    --flash-size 32mb \
    --partition-table partitions/xteink_x4_standard.bin \
    "$ELF" "$OUT_BIN"
  (cd "$DIST" && sha256sum vaachak-sticky.bin vaachak-sticky.elf > SHA256SUMS.txt)
  ls -lh "$OUT_BIN"
  echo "sticky_firmware_bin=${OUT_BIN}"
else
  echo "espflash not found: ELF built at ${DIST}/vaachak-sticky.elf, no merged image" >&2
fi

cat <<TXT
Flash (the Sticky's USB-C goes through a CH343 serial bridge):
  espflash flash --chip esp32s3 --flash-size 32mb \\
    --partition-table partitions/xteink_x4_standard.bin --monitor ${ELF}
TXT
