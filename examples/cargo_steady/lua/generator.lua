-- Generator engine controller; channels and behaviour: README.md, mc/generator.swmc.
on, lastkey, crank, integ, thr, clutch, running, auto, block, age = false, false, 0, 0.03, 0, 0, false, false, false, 0

local function prop(n, d)
    local v = property.getNumber(n)
    if v == nil or v ~= v or v == 0 then return d end
    return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

function onTick()
    local rps, k = input.getNumber(1), input.getBool(1)
    -- The hotkey switches the generator on and off; on, the starter cranks until the engine
    -- runs (at most 5 s).
    if k and not lastkey then
        on, auto, block = not on, false, on
        crank = on and 300 or 0
    end
    lastkey = k
    -- Low battery starts it by itself (the fans and the sensor need the power); it stops again
    -- when the battery is nearly full, unless it was switched on by hand.
    -- (not in the first seconds, before the battery's reading is there; not after it was
    -- switched off by hand, until the battery has recovered)
    local charge = input.getNumber(2)
    age = age + 1
    if charge > 0.8 then block = false end
    if not on and not block and age > 120 and charge < prop("Auto start charge", 0.5) then
        on, auto, crank = true, true, 300
    elseif auto and charge > 0.95 then
        on, auto = false, false
    end
    local set = prop("Generator RPS", 12)
    running = on and (rps > 3 or (running and rps > 1))
    if running then crank = 0 end
    local starter = on and crank > 0
    if crank > 0 then crank = crank - 1 end

    -- Governor (PI) on engine speed.
    local err = set - rps
    if running then integ = clamp(integ + err * 0.0008, 0, 0.8) end
    local t = clamp(integ + err * 0.03, 0, 1)
    if starter then t = math.max(t, prop("Crank throttle", 0.2)) end
    if not (running or starter) then t, integ = 0, 0.03 end
    -- Throttle opens over 0.5 s at most, closes at once.
    thr = math.min(t, thr + 1 / 30)

    -- Clutch to the generator: closes slowly once the engine is near its speed, opens at once
    -- when it sags.
    if running and rps > set * 0.8 then
        clutch = math.min(1, clutch + prop("Clutch rate", 0.3) / 60)
    elseif not running or rps < set * 0.5 then
        clutch = 0
    end

    output.setNumber(1, thr)
    output.setNumber(2, thr * prop("Fuel ratio", 0.5))
    output.setNumber(3, clutch)
    output.setNumber(4, rps)
    output.setBool(1, starter)
    output.setBool(2, running)
    output.setBool(3, running)
    output.setBool(4, on)
end
