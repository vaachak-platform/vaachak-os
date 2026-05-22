#!/usr/bin/env bash
set -euo pipefail
ROOT="${1:-.}"
python3 "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/validate_flashcards_topic_read_fix.py" "$ROOT"
printf '%s\n' 'flashcards_topic_read_fix=ok'
