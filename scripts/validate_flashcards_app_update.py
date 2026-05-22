#!/usr/bin/env python3
from __future__ import annotations

import re
import sys
from pathlib import Path

QR_PATTERNS = ["QR Generator", "qr generator", "QrGenerator", "qr_generator", "QRGEN", "QRGNR"]
TEXT_EXTS = {".rs", ".toml", ".tom", ".txt", ".md", ".lua", ".json", ".yaml", ".yml"}
SCAN_ROOTS = ["target-xteink-x4", "core", "hal-xteink-x4", "examples/sd-card", "docs"]
BROKEN_PLACEHOLDER_CALL = re.compile(r'self\.open_placeholder\(\s*"[^"]*"\s*,\s*ReturnTarget::[A-Za-z0-9_]+\s*,\s*ctx\s*,?\s*\);', re.DOTALL)


def fail(msg: str) -> None:
    raise SystemExit(msg)


def assert_83(path: Path, root: Path) -> None:
    rel = path.relative_to(root)
    for part in rel.parts:
        if part in {".", ".."}:
            fail(f"bad path segment: {rel}")
        name = part
        if "." in name:
            base, ext = name.split(".", 1)
            if len(base) > 8 or len(ext) > 3:
                fail(f"not 8.3-safe: {rel}")
        elif len(name) > 8:
            fail(f"not 8.3-safe: {rel}")


def main(root: Path) -> None:
    app = root / "examples" / "sd-card" / "VAACHAK" / "APPS" / "FLASHCRD"
    required = [
        app / "APP.TOM",
        app / "MAIN.LUA",
        app / "TOPICS" / "INDEX.TXT",
        app / "TOPICS" / "SANSKRIT" / "CARDS.TXT",
        app / "TOPICS" / "SPANISH" / "CARDS.TXT",
    ]
    for path in required:
        if not path.exists():
            fail(f"missing required Flashcards file: {path}")
        assert_83(path, root / "examples" / "sd-card")

    index = (app / "TOPICS" / "INDEX.TXT").read_text(encoding="utf-8")
    if "SANSKRIT|Learn Sanskrit|CARDS.TXT" not in index:
        fail("Sanskrit topic missing from INDEX.TXT")
    if "SPANISH|Learn Spanish|CARDS.TXT" not in index:
        fail("Spanish topic missing from INDEX.TXT")

    main_lua = (app / "MAIN.LUA").read_text(encoding="utf-8")
    for token in ["TOPIC_INDEX", "load_topics", "load_cards", "on_key", "render"]:
        if token not in main_lua:
            fail(f"MAIN.LUA missing expected token: {token}")

    offenders = []
    for scan in SCAN_ROOTS:
        base = root / scan
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or path.suffix.lower() not in TEXT_EXTS:
                continue
            if ".flashcards_app_update_backup" in path.parts:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            rel_path = str(path.relative_to(root))
            if any(p in text for p in QR_PATTERNS):
                offenders.append(rel_path)
            if BROKEN_PLACEHOLDER_CALL.search(text):
                fail(f"broken 3-argument open_placeholder call remains in {rel_path}")
    if offenders:
        fail("QR Generator placeholder references remain:\n" + "\n".join(offenders[:20]))

    print("flashcards-layout=ok")
    print("flashcards-topics=ok")
    print("qr-generator-placeholder-removed=ok")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        fail("usage: validate_flashcards_app_update.py <repo-root>")
    main(Path(sys.argv[1]).resolve())
