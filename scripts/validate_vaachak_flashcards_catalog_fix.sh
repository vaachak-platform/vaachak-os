#!/usr/bin/env bash
set -euo pipefail
ROOT="${1:-.}"
python3 "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/validate_flashcards_catalog_fix.py" "$ROOT"
printf '%s\n' 'flashcards_catalog_fix=ok'
