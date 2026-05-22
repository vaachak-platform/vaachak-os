-- Vaachak Lua sample app: Panchang
-- X4 SD path: /VAACHAK/APPS/PANCHANG/MAIN.LUA
-- Logical app id: panchang
-- Required capabilities: display, input, storage, time

-- Optional VM proof expression. Build firmware with --features lua-vm to use it.
-- 1 selects the first non-comment record in DATA/Y2026.TXT.
vm_panchang_index_expression = "return 1 + 0"

return {
  id = "panchang",
  name = "Panchang",
}
