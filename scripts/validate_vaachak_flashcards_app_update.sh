#!/usr/bin/env bash
set -euo pipefail
ROOT="${1:-.}"
python3 "$ROOT/scripts/validate_flashcards_topic_read_fix.py" "$ROOT"
