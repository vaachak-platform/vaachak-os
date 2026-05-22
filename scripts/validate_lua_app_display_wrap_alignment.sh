#!/usr/bin/env bash
set -euo pipefail
HOME_RS="target-xteink-x4/src/vaachak_x4/apps/home.rs"
TOOL_RS="target-xteink-x4/src/vaachak_x4/lua/tool_stub_script.rs"
rg -q "fn draw_wrapped_lua_line" "$HOME_RS"
rg -q "fn draw_lua_app_text_screen" "$HOME_RS"
rg -q "crossink_internal::HEADER_RULE_Y \+ 16" "$HOME_RS"
rg -q "lua_app_content_bottom" "$HOME_RS"
rg -q "self.draw_lua_app_text_screen\(" "$HOME_RS"
rg -q "fonts::ui_list_font_fixed\(\)" "$HOME_RS"
if [ -f "$TOOL_RS" ]; then
  rg -q "line1: LuaToolText<384>" "$TOOL_RS"
  rg -q "line2: LuaToolText<384>" "$TOOL_RS"
  rg -q "line3: LuaToolText<384>" "$TOOL_RS"
fi
printf '%s\n' 'marker=lua-app-display-wrap-alignment-vaachak-ok'
