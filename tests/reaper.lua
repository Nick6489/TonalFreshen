-- SPDX-License-Identifier: MIT
-- Loads Tonal Alloy in both formats, and writes down how many presets REAPER lists.
local out = io.open(os.getenv("FRESHEN_RESULT"), "w")
reaper.InsertTrackAtIndex(0, false)
local track = reaper.GetTrack(0, 0)
for _, kind in ipairs({ "VST3", "CLAP" }) do
  local fx = reaper.TrackFX_AddByName(track, kind .. ":Tonal Alloy", false, -1)
  local index, count = -1, -1
  if fx >= 0 then index, count = reaper.TrackFX_GetPresetIndex(track, fx) end
  out:write(kind, " loaded=", tostring(fx >= 0), " presets=", tostring(count), "\n")
  -- the names, as far as REAPER tells them
  for i = 0, math.min(count, 40) - 1 do
    reaper.TrackFX_SetPresetByIndex(track, fx, i)
    local _, name = reaper.TrackFX_GetPreset(track, fx)
    out:write("  ", tostring(name), "\n")
  end
end
out:write("done\n")
out:close()
