#!/usr/bin/env python3
from __future__ import annotations

import re
import sys
from pathlib import Path

TEXT_EXTS = {".rs", ".toml", ".tom", ".txt", ".md", ".lua", ".json", ".yaml", ".yml"}
QR_PATTERNS = ["QR Generator", "qr generator", "QrGenerator", "qr_generator", "QRGEN", "QRGNR", "Offline QR helper"]
BROKEN_PLACEHOLDER_CALL = re.compile(
    r'self\.open_placeholder\(\s*"[^"]*"\s*,\s*ReturnTarget::[A-Za-z0-9_]+\s*,\s*ctx\s*,?\s*\);',
    re.DOTALL,
)


def fail(msg: str) -> None:
    raise SystemExit(msg)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def assert_contains(text: str, token: str, label: str) -> None:
    if token not in text:
        fail(f"missing {label}: {token}")


def assert_not_contains(text: str, token: str, label: str) -> None:
    if token in text:
        fail(f"unexpected {label}: {token}")


def assert_83(path: Path, root: Path) -> None:
    rel = path.relative_to(root)
    for part in rel.parts:
        if part in {".", ".."}:
            fail(f"bad path segment: {rel}")
        if part == ".DS_Store":
            fail(f"macOS metadata should not be shipped: {rel}")
        if "." in part:
            base, ext = part.split(".", 1)
            if len(base) > 8 or len(ext) > 3:
                fail(f"not 8.3-safe: {rel}")
        elif len(part) > 8:
            fail(f"not 8.3-safe: {rel}")


def main(root: Path) -> None:
    root = root.resolve()
    home = read(root / "target-xteink-x4/src/vaachak_x4/apps/home.rs")
    handle = read(root / "target-xteink-x4/src/vaachak_x4/x4_kernel/kernel/handle.rs")
    mod_rs = read(root / "target-xteink-x4/src/vaachak_x4/lua/mod.rs")
    flashcards_rs_path = root / "target-xteink-x4/src/vaachak_x4/lua/flashcards_script.rs"
    if not flashcards_rs_path.exists():
        fail("missing flashcards_script.rs")
    flashcards_rs = read(flashcards_rs_path)

    assert_contains(home, "const TOOLS_CATEGORY_ITEM_COUNT: usize = 6;", "Tools count without QR placeholder")
    assert_contains(home, "1 => 2,", "Productivity item count including Flashcards")
    assert_contains(home, '(1, 1) => "Flashcards"', "Flashcards Productivity title")
    assert_contains(home, "ShowLuaFlashcards", "Flashcards Home state")
    assert_contains(home, "fn open_lua_flashcards", "Flashcards open route")
    assert_contains(home, "fn draw_lua_flashcards", "Flashcards draw route")
    assert_contains(home, "fn on_event_lua_flashcards", "Flashcards event route")
    assert_contains(home, "read_lua_flashcards_topic_index_start", "explicit topic index loader")
    assert_contains(home, "FLASHCARDS_DEFAULT_TOPIC_INDEX", "seed topic fallback")
    assert_contains(home, "read_lua_flashcards_topic_cards_start", "topic card loader")
    assert_contains(handle, "read_lua_flashcards_topic_index_start", "handle explicit topic index reader")
    assert_contains(handle, "read_file_start_in_four_subdir", "fixed-depth topic index reader")
    assert_contains(handle, "read_lua_flashcards_topic_cards_start", "handle topic card reader")
    assert_contains(handle, "VAACHAK/APPS/FLASHCRD/TOPICS", "fixed Flashcards topic root")
    assert_contains(mod_rs, "pub mod flashcards_script;", "Lua flashcards module export")
    assert_contains(flashcards_rs, "FLASHCARDS_DEFAULT_TOPIC_INDEX", "seed topic fallback index")
    assert_contains(flashcards_rs, "topic_folder_at", "topic selection parser")
    assert_contains(flashcards_rs, "front|back|hint", "card format contract")
    assert_contains(flashcards_rs, "is_safe_topic_folder", "8.3 topic folder guard")
    assert_not_contains(home, "Offline QR helper", "QR helper detail")
    if BROKEN_PLACEHOLDER_CALL.search(home):
        fail("broken 3-argument open_placeholder call remains in home.rs")

    app = root / "examples/sd-card/VAACHAK/APPS/FLASHCRD"
    required = [
        app / "APP.TOM",
        app / "MAIN.LUA",
        app / "TOPICS/INDEX.TXT",
        app / "TOPICS/SANSKRIT/CARDS.TXT",
        app / "TOPICS/SPANISH/CARDS.TXT",
    ]
    for path in required:
        if not path.exists():
            fail(f"missing required Flashcards file: {path.relative_to(root)}")
        assert_83(path, root / "examples/sd-card")

    index = read(app / "TOPICS/INDEX.TXT")
    assert_contains(index, "SANSKRIT|Learn Sanskrit|CARDS.TXT", "Sanskrit topic")
    assert_contains(index, "SPANISH|Learn Spanish|CARDS.TXT", "Spanish topic")
    main_lua = read(app / "MAIN.LUA")
    for token in ["TOPIC_INDEX", "load_topics", "load_cards", "on_key", "render"]:
        assert_contains(main_lua, token, f"MAIN.LUA token {token}")

    offenders: list[str] = []
    for scan in ["target-xteink-x4", "core", "hal-xteink-x4", "examples/sd-card", "docs"]:
        base = root / scan
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or path.suffix.lower() not in TEXT_EXTS:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            if any(pattern in text for pattern in QR_PATTERNS):
                offenders.append(str(path.relative_to(root)))
    if offenders:
        fail("QR placeholder references remain:\n" + "\n".join(offenders[:20]))

    print("flashcards-productivity-route=ok")
    print("flashcards-topic-index-read=ok")
    print("flashcards-topic-loader=ok")
    print("tools-qr-placeholder-removed=ok")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        fail("usage: validate_flashcards_topic_read_fix.py <repo-root>")
    main(Path(sys.argv[1]))
