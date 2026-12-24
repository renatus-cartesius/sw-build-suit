-- Lookout: reads radar and sonar distances, outputs a hazard level.
-- 0 safe, 0.1-0.9 cautious, 1.0 stop (cuts drives in autopilot).
-- Radar: distance (m) on ch1, target found on bool1.
-- Sonar: distance (m) on ch2, signal strength on ch3, target found on bool2.
-- Active on bool3. Inactive resets hazard to 0.
-- Holds hazard briefly during sensor dropout to avoid flicker.
-- Hard stop <=65 m (stopping distance from 14 m/s, coasting 50 m).
-- Proportional caution 65-300 m.

local HOLD_TICKS = 20      -- ~0.33 s hold during dropout
local HARD_STOP = 65       -- metres: immediate hard stop
local CAUTION_MAX = 300    -- metres: beyond this, no caution
local SELF_FILTER = 2      -- metres: ignore own-hull/propeller returns

local hold = 0
local hold_age = 0

local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

function onTick()
    local active = input.getBool(3)
    if not active then
        output.setNumber(1, 0)
        output.setBool(1, false)
        output.setBool(2, false)
        output.setNumber(2, 0)
        hold, hold_age = 0, 0
        return
    end

    -- Read both sensors; take the closest valid reading.
    local r_dist = input.getNumber(1)
    local r_found = input.getBool(1)
    local s_dist = input.getNumber(2)
    local s_found = input.getBool(2)

    local d = 1e6
    if r_found and r_dist and r_dist > SELF_FILTER then
        d = r_dist
    end
    if s_found and s_dist and s_dist > SELF_FILTER and s_dist < d then
        d = s_dist
    end

    -- Compute raw hazard from closest distance (instant, no smoothing).
    local raw = 0
    if d < 1e5 then
        if d <= HARD_STOP then
            raw = 1.0
        elseif d < CAUTION_MAX then
            raw = 1.0 - (d - HARD_STOP) / (CAUTION_MAX - HARD_STOP)
        end
    end

    -- Hold during short dropouts so a single missed tick does not clear the hazard.
    if raw > 0 then
        hold, hold_age = raw, 0
    elseif hold_age < HOLD_TICKS then
        hold_age = hold_age + 1
        raw = hold
    else
        hold, hold_age = 0, 0
    end

    local closest = 1e6
    if r_found and r_dist and r_dist > SELF_FILTER then closest = r_dist end
    if s_found and s_dist and s_dist > SELF_FILTER and s_dist < closest then closest = s_dist end

    output.setNumber(1, clamp(raw, 0, 1))
    output.setBool(1, r_found and r_dist ~= nil and r_dist > SELF_FILTER and r_dist < 500)
    output.setBool(2, s_found and s_dist ~= nil and s_dist > SELF_FILTER and s_dist < 500)
    output.setNumber(2, closest < 1e5 and closest or 0)
end
