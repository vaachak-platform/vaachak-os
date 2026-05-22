#!/usr/bin/env python3
from pathlib import Path
import sys

root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path('.')

def read(rel: str) -> str:
    path = root / rel
    if not path.exists():
        raise SystemExit(f"missing {rel}")
    return path.read_text(encoding='utf-8')

def require(text: str, needle: str, label: str) -> None:
    if needle not in text:
        raise SystemExit(f"missing {label}: {needle}")

home = read('target-xteink-x4/src/vaachak_x4/apps/home.rs')
flashcards = read('target-xteink-x4/src/vaachak_x4/lua/flashcards_script.rs')
handle = read('target-xteink-x4/src/vaachak_x4/x4_kernel/kernel/handle.rs')
modrs = read('target-xteink-x4/src/vaachak_x4/lua/mod.rs')

require(flashcards, 'vaachak-lua-flashcards-image-cards-ok', 'image-card marker')
require(flashcards, 'FlashcardKind::Image', 'image card enum')
require(flashcards, 'IMG|front|back|hint', 'image row contract')
require(flashcards, 'MissingTopicImage', 'missing image diagnostic source')
require(flashcards, 'image_file(&self)', 'image file accessor')
require(flashcards, 'is_safe_image_ref', 'safe image ref validator')

require(home, 'FLASHCARDS_X4B_FILE_LEN', 'X4B file length constant')
require(home, 'flashcards_image_buf', 'image buffer field')
require(home, 'load_lua_flashcards_image', 'image load function')
require(home, 'valid_flashcards_x4b', 'X4B header validation')
require(home, 'strip.blit_1bpp', 'X4B blit path')
require(home, 'self.flashcards_screen.is_image_card()', 'image-card branch')

require(handle, 'read_lua_flashcards_topic_image_start', 'kernel image read method')
require(handle, 'is_safe_flashcards_image_file', 'image filename validation')
require(handle, 'VAACHAK/APPS/FLASHCRD/TOPICS/{}/IMG', 'topic image path')

require(modrs, 'pub mod flashcards_script;', 'flashcards module export')

app = root / 'examples/sd-card/VAACHAK/APPS/FLASHCRD'
if not app.exists():
    raise SystemExit('missing examples Flashcards image app')
expected = {'SANSKRIT': 108, 'SPANISH': 135}
for topic, count in expected.items():
    cards = app / 'TOPICS' / topic / 'CARDS.TXT'
    if not cards.exists():
        raise SystemExit(f'missing {cards}')
    rows = [line.strip() for line in cards.read_text(encoding='utf-8').splitlines() if line.strip() and not line.startswith('#')]
    if len(rows) != count:
        raise SystemExit(f'{topic} expected {count} image rows, found {len(rows)}')
    for row in rows[:3] + rows[-3:]:
        parts = row.split('|')
        if len(parts) < 4 or parts[0] != 'IMG':
            raise SystemExit(f'bad image row in {topic}: {row}')
        for rel in parts[1:3]:
            image_path = app / 'TOPICS' / topic / rel
            if not image_path.exists():
                raise SystemExit(f'missing image file {image_path}')
            data = image_path.read_bytes()
            if len(data) != 48012:
                raise SystemExit(f'bad X4B size {image_path}: {len(data)}')
            if data[:4] != b'X4B1':
                raise SystemExit(f'bad X4B magic {image_path}')
            width = int.from_bytes(data[4:6], 'little')
            height = int.from_bytes(data[6:8], 'little')
            stride = int.from_bytes(data[8:10], 'little')
            if (width, height, stride) != (480, 800, 60):
                raise SystemExit(f'bad X4B header {image_path}: {(width, height, stride)}')

print('flashcards-image-card-support=ok')
print('flashcards-image-render-path=ok')
print('flashcards-image-assets=ok')
print('sanskrit-image-cards=108')
print('spanish-image-cards=135')
