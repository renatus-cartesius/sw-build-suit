-- Radar Decoder: reads radar_advanced composite data, finds the nearest forward target.
-- Radar Data composite: bool ch1-8 = target N found, number ch(4N-3) = distance (m),
-- ch(4N-2) = azimuth (turns, left -), ch(4N-1) = elevation (turns), ch(4N) = age (ticks).
-- Outputs closest forward target's distance and found status.
-- Active on bool 32 to preserve all 8 radar target-found booleans.

local FWD_AZIMUTH = 0.06  -- max |azimuth| (turns) for "forward" (~22 deg half-angle)
local MAX_TARGETS = 8

function onTick()
    local active = input.getBool(32)
    if not active then
        output.setNumber(1, 0)
        output.setBool(1, false)
        return
    end

    local closest = 1e6
    for n = 1, MAX_TARGETS do
        if input.getBool(n) then
            local base = (n - 1) * 4 + 1
            local dist = input.getNumber(base) or 0
            local az = input.getNumber(base + 1) or 0
            if dist > 0 and math.abs(az) <= FWD_AZIMUTH and dist < closest then
                closest = dist
            end
        end
    end

    if closest < 1e6 then
        output.setNumber(1, closest)
        output.setBool(1, true)
    else
        output.setNumber(1, 0)
        output.setBool(1, false)
    end
end
