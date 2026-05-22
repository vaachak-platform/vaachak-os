#!/usr/bin/env bash
set -euo pipefail
ROOT="${1:-.}"
python3 "$(dirname "$0")/validate_flashcards_image_assets.py" "$ROOT"
