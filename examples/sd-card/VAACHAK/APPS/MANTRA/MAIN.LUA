-- Vaachak Lua sample app: Daily Mantra
-- X4 SD path: /VAACHAK/APPS/MANTRA/MAIN.LUA
-- The runtime reads a safe Lua declaration subset from this file.
display_title = "Daily Mantra"
display_footer = "Back exits safely to Tools"

-- Optional VM proof expressions. Build firmware with --features lua-vm to use them.
vm_expression = "return 108 + 0"
vm_day_expression = "return 'Monday'"

-- The visible mantra content is read from /VAACHAK/APPS/MANTRA/MANTRAS.TXT.
-- MANTRAS.TXT records use | as a separator, for example:
-- Monday|Om Namah Shivaya|A steady mind turns every page into practice.
-- The | separator is not displayed on device.
-- vaachak-api: system.log(1)
-- vaachak-api: system.exit(0)
-- vaachak-api: display.clear(0)
-- vaachak-api: display.text(3)
-- vaachak-api: display.refresh(0)
-- vaachak-api: input.up(0)
-- vaachak-api: input.down(0)
-- vaachak-api: input.select(0)
-- vaachak-api: input.back(0)
-- vaachak-api: storage.read_app_file(1)
-- vaachak-api: storage.read_app_state(1)
-- vaachak-api: storage.write_app_state(2)
-- vaachak-api: time.date(0)
-- vaachak-storage: read_app_file MANTRAS.TXT

return {
  id = "daily_mantra",
  name = "Daily Mantra",
}
