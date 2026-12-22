-- Reel intro/outro skip. The player sets user-data/reel-skips to a list of
-- {start, end} intervals (seconds). Each interval is skipped once.
local skips = {}
local done = {}

local function update(_, value)
    if type(value) == "table" then
        skips = value
    end
end

mp.observe_property("user-data/reel-skips", "native", update)

mp.add_periodic_timer(0.5, function()
    local pos = mp.get_property_number("time-pos")
    if not pos then
        return
    end
    for i, skip in ipairs(skips) do
        if not done[i] and pos >= skip.start and pos < skip["end"] - 1 then
            mp.commandv("seek", skip["end"], "absolute")
            done[i] = true
            mp.osd_message("Skipped intro/outro", 1)
        end
    end
end)
