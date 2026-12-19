-- SPDX-License-Identifier: MIT
-- Loads Tonal Alloy in the formats that FRESHEN_FORMATS names, writes down how many presets REAPER
-- lists, and opens the window of the plugin.
local out = io.open(os.getenv("FRESHEN_RESULT"), "w")
reaper.InsertTrackAtIndex(0, false)
local track = reaper.GetTrack(0, 0)
for kind in os.getenv("FRESHEN_FORMATS"):gmatch("%w+") do
  local fx = reaper.TrackFX_AddByName(track, kind .. ":Tonal Alloy", false, -1)
  local index, count = -1, -1
  if fx >= 0 then
    index, count = reaper.TrackFX_GetPresetIndex(track, fx)
    reaper.TrackFX_Show(track, fx, 3)
  end
  out:write(kind, " loaded=", tostring(fx >= 0), " presets=", tostring(count), "\n")
end
out:write("done\n")
out:close()
