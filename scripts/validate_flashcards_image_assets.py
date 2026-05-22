#!/usr/bin/env python3
from pathlib import Path
import sys
root=Path(sys.argv[1]) if len(sys.argv)>1 else Path('.')
app=root/'sd-card'/'VAACHAK'/'APPS'/'FLASHCRD'
expected={'SANSKRIT':108,'SPANISH':135}
for topic,count in expected.items():
    cards=app/'TOPICS'/topic/'CARDS.TXT'
    if not cards.exists(): raise SystemExit(f'missing {cards}')
    rows=[l.strip() for l in cards.read_text(encoding='utf-8').splitlines() if l.strip() and not l.startswith('#')]
    if len(rows)!=count: raise SystemExit(f'{topic} expected {count} rows, found {len(rows)}')
    for row in rows:
        parts=row.split('|')
        if len(parts)<4 or parts[0] != 'IMG': raise SystemExit(f'bad image row: {row}')
        for rel in parts[1:3]:
            p=app/'TOPICS'/topic/rel
            if not p.exists(): raise SystemExit(f'missing image {p}')
            data=p.read_bytes()
            if len(data)!=48012: raise SystemExit(f'bad image size {p}: {len(data)}')
            if data[:4]!=b'X4B1': raise SystemExit(f'bad magic {p}')
            if (int.from_bytes(data[4:6],"little"),int.from_bytes(data[6:8],"little"),int.from_bytes(data[8:10],"little")) != (480,800,60): raise SystemExit(f'bad header {p}')
print('flashcards-image-assets=ok')
print('sanskrit-image-cards=108')
print('spanish-image-cards=135')
