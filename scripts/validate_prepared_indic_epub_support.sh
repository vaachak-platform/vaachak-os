#!/usr/bin/env bash
# Checks the prepared-book (FCACHE) pipeline: the generator's tests, the shared
# firmware contract, and, for each UTF-8 TXT book given, a full cache build with
# the command-line generator. EPUB books are prepared at vaachak.org/convert,
# which runs the same generator compiled to WebAssembly.
#
#   scripts/validate_prepared_indic_epub_support.sh [BOOK.TXT ...]
#
# Fonts for the TXT builds are looked up in $NOTO_FONTS_DIR (default:
# website/public/fonts/noto, filled by scripts/build_website.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

GEN=tools/prepared_txt_real_vfnt
READER=target-xteink-x4/src/vaachak_x4/x4_apps/apps/reader/prepared_txt.rs

grep -q 'CACHE_FORMAT_PAGE_LOCAL: usize = 2' "$READER" "$GEN/src/lib.rs"
grep -q 'FONT_PREFIXES' "$READER"
grep -q 'MAX_PAGE_FONTS' "$READER" "$GEN/src/lib.rs"
grep -q 'page_local_file_name' "$READER" "$GEN/src/lib.rs"
grep -q 'struct PageBudget' "$GEN/src/lib.rs"
grep -q 'resource_split_pages' "$GEN/src/lib.rs"

cargo test --release --manifest-path "$GEN/Cargo.toml"

if [[ $# -gt 0 ]]; then
  FONTS="${NOTO_FONTS_DIR:-website/public/fonts/noto}"
  if [[ ! -f "$FONTS/NotoSans-Regular.ttf" ]]; then
    echo "missing fonts in $FONTS: run scripts/build_website.sh or set NOTO_FONTS_DIR" >&2
    exit 1
  fi
  font_args=(--latin-font "$FONTS/NotoSans-Regular.ttf")
  for pair in devanagari:Devanagari gujarati:Gujarati bengali:Bengali gurmukhi:Gurmukhi \
    odia:Oriya tamil:Tamil telugu:Telugu kannada:Kannada malayalam:Malayalam \
    olchiki:OlChiki meeteimayek:MeeteiMayek; do
    key="${pair%%:*}"
    file="$FONTS/NotoSans${pair#*:}-Regular.ttf"
    if [[ -f "$file" ]]; then font_args+=("--$key-font" "$file"); fi
  done
  out="$(mktemp -d)"
  trap 'rm -rf "$out"' EXIT
  for book in "$@"; do
    name="$(basename "$book" | tr '[:lower:]' '[:upper:]')"
    cargo run --quiet --release --manifest-path "$GEN/Cargo.toml" -- \
      --book "$book" --device-path "$name" "${font_args[@]}" --out "$out"
  done
fi

echo 'prepared-indic-epub-support=passed'
