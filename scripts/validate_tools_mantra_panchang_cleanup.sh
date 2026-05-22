#!/usr/bin/env bash
set -euo pipefail
HOME="target-xteink-x4/src/vaachak_x4/apps/home.rs"
DAILY="target-xteink-x4/src/vaachak_x4/lua/daily_mantra_script.rs"

[ -f "$HOME" ] || { echo "missing $HOME" >&2; exit 1; }
[ -f "$DAILY" ] || { echo "missing $DAILY" >&2; exit 1; }

rg -n 'const TOOLS_CATEGORY_ITEM_COUNT: usize = 7;' "$HOME" >/dev/null
python3 - <<'PY'
from pathlib import Path
import re, sys
home = Path('target-xteink-x4/src/vaachak_x4/apps/home.rs').read_text()
daily = Path('target-xteink-x4/src/vaachak_x4/lua/daily_mantra_script.rs').read_text()

def fn_body(name):
    for prefix in (f"    fn {name}(", f"    const fn {name}("):
        start = home.find(prefix)
        if start != -1:
            break
    else:
        raise SystemExit(f'missing function {name}')
    brace = home.find('{', start)
    depth = 0
    i = brace
    in_str = False
    esc = False
    while i < len(home):
        ch = home[i]
        if in_str:
            if esc: esc = False
            elif ch == '\\': esc = True
            elif ch == '"': in_str = False
        else:
            if ch == '"': in_str = True
            elif ch == '{': depth += 1
            elif ch == '}':
                depth -= 1
                if depth == 0:
                    return home[start:i+1]
        i += 1
    raise SystemExit(f'unclosed function {name}')

count = fn_body('category_item_count')
if '1 => 1,' not in count:
    raise SystemExit('Productivity item count is not one')

titles = fn_body('category_item_title')
for forbidden in ['(1, 0) => "Daily Mantra"', '(1, 2) => "Panchang"', '(1, 3) => "Lua Calendar"']:
    if forbidden in titles:
        raise SystemExit(f'forbidden Productivity launcher remains: {forbidden}')
for required in ['(1, 0) => "Calendar"', '(5, 1) => "Daily Mantra"', '(5, 2) => "Panchang"', '(5, 5) => "Daily Gita Quote"']:
    if required not in titles:
        raise SystemExit(f'missing launcher title: {required}')

open_fn = fn_body('open_category_item')
for required in ['(1, _) => {', 'self.open_calendar(ctx);', '(5, 1) => {\n                self.open_lua_daily_mantra(ctx);', '(5, 2) => {\n                self.open_lua_panchang(ctx);']:
    if required not in open_fn:
        raise SystemExit(f'missing routing: {required}')
if '(1, 0) => {\n                self.open_daily_mantra(ctx);' in open_fn:
    raise SystemExit('native Daily Mantra route still exposed in Productivity')

if 'Loaded from /VAACHAK/APPS/MANTRA' in daily or 'Loaded: APP.TOM + MAIN.LUA + MANTRAS.TXT' in daily:
    raise SystemExit('Daily Mantra Loaded display string remains')
if 'screen.footer.clear();' not in daily:
    raise SystemExit('Daily Mantra footer is not cleared on successful SD load')
PY
printf 'marker=tools-mantra-panchang-placement-vaachak-ok\n'
