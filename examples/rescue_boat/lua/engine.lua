-- Diesel engine controller; channels and behaviour: README.md, mc/engine.swmc.
crank, wait, integ, thr, clutch, running, rev, last_rps = 0, 0, 0.03, 0, 0, false, false, 0

local function prop(n, d)
    local v = property.getNumber(n)
    if v == nil or v ~= v or v == 0 then return d end
    return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

function onTick()
    local d, rps, temp, on = clamp(input.getNumber(1), -1, 1), input.getNumber(2), input.getNumber(3), input.getBool(1)
    local idle, top = prop("Idle RPS", 4), prop("Max RPS", 20)

    -- Start: crank up to 5 s until it runs, then 2 s rest before another try.
    running = on and (rps > idle * 0.6 or (running and rps > idle * 0.3))
    if running or not on then
        crank, wait = 0, 0
    elseif crank == 0 and wait == 0 then
        crank = 300
    end
    local starter = crank > 0
    if crank > 0 then
        crank = crank - 1
        if crank == 0 then wait = 120 end
    elseif wait > 0 then
        wait = wait - 1
    end

    -- Governor (PI) on engine speed: idle at no demand, up to Max RPS at full demand.
    -- The speed rises only as far as the clutch has closed: an engine revved up behind an open
    -- clutch kicks the propeller (and rolls the boat) when the clutch bites.
    local set = idle + math.abs(d) * (top - idle) * clutch
    local err = set - rps
    local t = integ + err * 0.06
    -- Integrate only while the throttle is not pinned (no wind-up while the clutch takes up).
    if running and (t > 0 or err > 0) and (t < 1 or err < 0) then integ = clamp(integ + err * 0.0005, 0, 0.9) end
    t = clamp(integ + err * 0.06, 0, 1)
    if starter then t = math.max(t, prop("Crank throttle", 0.4)) end
    if not (running or starter) then t, integ = 0, 0.03 end
    -- Opens over 0.5 s at most, closes at once.
    thr = math.min(t, thr + 1 / 30)

    -- Clutch and reverse gear: the clutch closes slowly while there is demand, backs off while
    -- the engine sags, opens at once without demand, on a stall, or to change direction; the
    -- gear changes only with the clutch open.
    local want = d > 0.05 and 1 or (d < -0.05 and -1 or 0)
    local wrev = want < 0
    if not running or want == 0 or wrev ~= rev or rps < idle * 0.7 then
        clutch = 0
        if wrev ~= rev and want ~= 0 then rev = wrev end
    elseif rps < set * 0.6 and clutch < 1 then
        -- Slipping in: the load (a propeller the water still turns the other way) drags the
        -- engine down; ease off quickly until it recovers.
        clutch = math.max(0, clutch - 3 / 60)
    elseif rps > idle * 0.8 then
        clutch = math.min(1, clutch + prop("Clutch rate", 0.5) / 60)
    end

    output.setNumber(1, thr)
    output.setNumber(3, clutch)
    output.setNumber(4, rps)
    output.setBool(1, starter)
    output.setBool(2, rev)
    output.setBool(3, running)
    output.setBool(4, running and temp > prop("Fan on temp", 80))
end
