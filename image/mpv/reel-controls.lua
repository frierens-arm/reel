-- Reel playback controls shown over the film.
-- F8 gives a clearly named sleep timer choice on the playback screen:
-- press F8 to cycle Off -> 15 -> 30 -> 60 -> 120 minutes. When it reaches
-- zero mpv quits, and Reel's playback loop saves the watch position.
local choices = { 0, 15, 30, 60, 120 }
local idx = 1
local remaining = 0

local ov = mp.create_osd_overlay("ass-events")
ov.res_x = 1280
ov.res_y = 720
ov.z = 100

local function refresh_overlay()
    local label
    if remaining > 0 then
        label = string.format("Sleep timer: %d:%02d left  ·  F8 changes  ·  F9 clears", math.floor(remaining / 60), remaining % 60)
        ov.data = "{\\an9\\fs20\\bord2\\shad0\\1c&H7AD9FF&}" .. label
    else
        label = "Sleep timer: off  ·  F8 sets a timer"
        ov.data = "{\\an9\\fs18\\bord2\\shad0\\1c&HFFFFFF&\\alpha&H50&}" .. label
    end
    ov:update()
end

local function set_minutes(mins)
    idx = 1
    for i, v in ipairs(choices) do
        if v == mins then idx = i end
    end
    remaining = mins * 60
    refresh_overlay()
end

local function cycle()
    idx = idx % #choices + 1
    local mins = choices[idx]
    if mins == 0 then
        remaining = 0
        mp.osd_message("Sleep timer: off", 2)
    else
        remaining = mins * 60
        mp.osd_message(string.format("Sleep timer: %d minutes. Playback stops and Reel saves your position.", mins), 3)
    end
    refresh_overlay()
end

mp.add_key_binding("F8", "reel-sleep-cycle", cycle)

mp.add_key_binding("F9", "reel-sleep-clear", function()
    remaining = 0
    idx = 1
    mp.osd_message("Sleep timer cleared", 2)
    refresh_overlay()
end)

mp.register_event("file-loaded", function()
    -- Each new film starts with the timer off; the Reel session timer in
    -- Settings still applies across the whole session.
    remaining = 0
    idx = 1
    refresh_overlay()
end)

mp.add_periodic_timer(1, function()
    if remaining > 0 then
        remaining = remaining - 1
        if remaining <= 0 then
            remaining = 0
            refresh_overlay()
            mp.osd_message("Sleep timer: playback stopped. Reel saves your position.", 3)
            mp.commandv("quit")
        else
            refresh_overlay()
        end
    end
end)

refresh_overlay()
