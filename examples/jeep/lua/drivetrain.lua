-- Jeep drivetrain controller; channels and behaviour: README.md, mc/drivetrain.swmc.

local GEARS = {
    [-1] = { true, false, false, true },
    [1] = { true, false, false, false },
    [2] = { false, false, true, false },
    [3] = { true, false, true, false },
    [4] = { false, true, true, false },
    [5] = { true, true, true, false },
}
local NEUTRAL = { false, false, false, false }
local RATIO = { [-1] = 8, [0] = 0, [1] = 8, [2] = 6, [3] = 4, [4] = 3, [5] = 2 }

gear, shifting, crank, integ, clutch, thr, ci, last_rps = 0, 0, 0, 0.03, 0, 0, 0, 0
handbrake, lights, running = true, false, false
local last = {}

local function prop(n, d)
    local v = property.getNumber(n)
    if v == nil or v ~= v or v == 0 then return d end
    return v
end
local function pressed(ch)
    local v = input.getBool(ch)
    local e = v and not last[ch]
    last[ch] = v
    return e
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

function onTick()
    local idle = prop("Idle RPS", 5)
    local max_rps = prop("Max RPS", 18)
    local launch = prop("Launch RPS", 8)
    local rate = prop("Clutch rate", 0.6) / 60
    local steer, drive, rps = input.getNumber(1), input.getNumber(2), input.getNumber(3)
    local speed = math.abs(input.getNumber(4))

    if pressed(1) and gear < 5 then gear = gear + 1; shifting = 20 end
    if pressed(2) and gear > -1 then gear = gear - 1; shifting = 20 end
    if pressed(4) then handbrake = not handbrake end
    if pressed(5) then lights = not lights end

    -- Starter: a press (or a latched key) cranks until the engine runs, at most 5 s.
    if pressed(3) then crank = 300 end
    running = rps > idle * 0.6 or (running and rps > 1)
    if running then crank = 0 end
    local starter = crank > 0
    if crank > 0 then crank = crank - 1 end

    local pedal = gear >= 0 and drive or -drive
    local brake = clamp(-pedal, 0, 1)
    pedal = clamp(pedal, 0, 1)
    if shifting > 0 then pedal = 0; shifting = shifting - 1 end

    -- Idle governor (PI) under the pedal; rev limiter over it.
    local err = idle - rps
    if running then integ = clamp(integ + err * 0.0008, 0, 0.3) end
    local throttle = math.max(clamp(integ + err * 0.03, 0, 0.4), pedal)
    throttle = math.min(throttle, clamp((max_rps - 2.5 - rps) * 0.25, 0, 1))
    if starter then throttle = math.max(throttle, prop("Crank throttle", 0.2)) end
    if not running and not starter then throttle = 0; integ = 0.03 end

    -- Clutch: PID on engine speed while pulling away (holds the engine near the launch speed,
    -- lets go at once when it sags); ramps to fully closed once the wheels keep up.
    local out = speed / (6.2832 * prop("Wheel radius", 0.58)) * RATIO[gear]
    local e, d = rps - (launch + (launch - idle) * pedal), (rps - last_rps) * 60
    last_rps = rps
    if brake > 0 or shifting > 0 or gear == 0 or not running or (pedal < 0.05 and out < launch) then
        ci = math.max(0, ci - 0.1)
        clutch = math.min(clutch, ci)
    elseif rps - out < 1 and out > idle then
        ci = math.min(1, ci + rate)
        clutch = ci
    else
        ci = clamp(ci + e * prop("Clutch I", 0.02) / 60, 0, 1)
        clutch = clamp(ci + e * prop("Clutch P", 0.005) + math.min(d, 0) * prop("Clutch D", 0), 0, 1)
        throttle = math.min(throttle, clamp(0.7 - e * 0.1, 0.05, 1))
    end
    if rps < idle * 0.9 then clutch, ci = 0, 0 end

    -- Throttle opens over 0.5 s at most, closes at once.
    thr = math.min(throttle, thr + 1 / 30)
    throttle = thr
    local g = GEARS[gear] or NEUTRAL
    output.setNumber(1, throttle)
    output.setNumber(2, throttle * prop("Fuel ratio", 0.5))
    output.setNumber(3, clutch)
    output.setNumber(4, brake)
    output.setNumber(5, -steer)
    output.setNumber(6, gear)
    output.setNumber(7, rps)
    output.setNumber(8, steer)
    output.setNumber(9, speed * 3.6)
    output.setBool(1, starter)
    for i = 1, 4 do output.setBool(i + 1, g[i]) end
    output.setBool(6, handbrake)
    output.setBool(7, lights)
    output.setBool(8, true)
    output.setBool(9, running)
end
