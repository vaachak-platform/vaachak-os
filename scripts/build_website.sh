#!/usr/bin/env bash
# Build the generated assets of the vaachak.org website (website/public):
#   - convert/prepared_txt_wasm.wasm: tools/prepared_txt_real_vfnt compiled to WebAssembly
#   - fonts/noto/*.ttf + OFL.txt: static Noto Sans faces (SIL OFL 1.1), checksum-pinned
# Then deploy with:  (cd website && npx wrangler deploy)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PUBLIC="$ROOT/website/public"
WASM_CRATE="$ROOT/tools/prepared_txt_wasm"
FONT_DIR="$PUBLIC/fonts/noto"
NOTO_BASE="https://raw.githubusercontent.com/notofonts/notofonts.github.io/main/fonts"

echo "==> building converter engine (wasm32-unknown-unknown)"
rustup target add wasm32-unknown-unknown >/dev/null
cargo build --manifest-path "$WASM_CRATE/Cargo.toml" --release --target wasm32-unknown-unknown
cp "$WASM_CRATE/target/wasm32-unknown-unknown/release/prepared_txt_wasm.wasm" "$PUBLIC/convert/prepared_txt_wasm.wasm"
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -O3 "$PUBLIC/convert/prepared_txt_wasm.wasm" -o "$PUBLIC/convert/prepared_txt_wasm.wasm"
fi

sha256() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

fetch() { # url dest sha256
  local url="$1" dest="$2" want="$3"
  if [[ -f "$dest" && "$(sha256 "$dest")" == "$want" ]]; then return; fi
  curl -fsSL "$url" -o "$dest.part"
  local got; got="$(sha256 "$dest.part")"
  if [[ "$got" != "$want" ]]; then
    rm -f "$dest.part"
    echo "checksum mismatch for $url" >&2
    echo "  expected $want" >&2
    echo "  got      $got" >&2
    echo "Upstream changed the file. Check it, then update the checksum in $0." >&2
    exit 1
  fi
  mv "$dest.part" "$dest"
}

echo "==> fetching Noto fonts"
mkdir -p "$FONT_DIR"
fetch "$NOTO_BASE/NotoSans/hinted/ttf/NotoSans-Regular.ttf" "$FONT_DIR/NotoSans-Regular.ttf" \
  478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823
fetch "$NOTO_BASE/NotoSansDevanagari/hinted/ttf/NotoSansDevanagari-Regular.ttf" "$FONT_DIR/NotoSansDevanagari-Regular.ttf" \
  4e3c66638958c3e2ab5d37f47a8deb89fffeb7be9985c665a519bbc7ba762313
fetch "$NOTO_BASE/NotoSansGujarati/hinted/ttf/NotoSansGujarati-Regular.ttf" "$FONT_DIR/NotoSansGujarati-Regular.ttf" \
  9b5a7aaeeb649a2e75a49d8b006a1f87db1b61c0df3b001609f4e0725d88dbf6
fetch "https://raw.githubusercontent.com/notofonts/devanagari/main/OFL.txt" "$FONT_DIR/OFL.txt" \
  a216f6f8d85c7228093e0ee5e258d9d377e6671f68acb4db1930b29583d0f331

echo "==> website ready in $PUBLIC"
ls -la "$PUBLIC/convert/prepared_txt_wasm.wasm" "$FONT_DIR"
