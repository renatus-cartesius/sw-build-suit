-- Jeep drivetrain controller (see README.md): starter, idle governor, rev limiter,
-- automatic clutch with lock-up, 5 gears + reverse.
-- In:  n1 steer, n2 drive, n3 engine rps, n4 speed; b1 up, b2 down, b3 start, b4 hb, b5 lights
-- Out: n1 air, n2 fuel, n3 clutch, n4 brake, n5 steer, n6 gear, n7 rps
--      b1 starter, b2-5 boxes A B C R, b6 handbrake, b7 lights, b8 fan, b9 running

local GEARS = {
    [-1] = { true, false, false, true },
    [1] = { true, false, false, false },
    [2] = { false, false, true, false },
    [3] = { true, false, true, false },
    [4] = { false, true, true, false },
    [5] = { true, true, true, false },
}
local NEUTRAL = { false, false, false, false }
local RATIO = { [-1] = 8, [1] = 8, [2] = 6, [3] = 4, [4] = 3, [5] = 2 }
local SHIFT_TICKS = 20

gear, shifting, crank, integ, clutch = 0, 0, 0, 0.03, 0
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
    local idle_rps = prop("Idle RPS", 5)
    local max_rps = prop("Max RPS", 18)
    local bite_rps = prop("Bite RPS", 25)
    local crank_thr = prop("Crank throttle", 0.2)
    local ratio = prop("Fuel ratio", 0.5)
    local radius = prop("Wheel radius", 0.58)
    local steer, drive, rps = input.getNumber(1), input.getNumber(2), input.getNumber(3)
    local speed = math.abs(input.getNumber(4))

    if pressed(1) and gear < 5 then gear = gear + 1; shifting = SHIFT_TICKS end
    if pressed(2) and gear > -1 then gear = gear - 1; shifting = SHIFT_TICKS end
    if pressed(4) then handbrake = not handbrake end
    if pressed(5) then lights = not lights end

    -- Starter: a press (or a latched key) cranks until the engine runs, at most 5 s.
    if pressed(3) then crank = 300 end
    running = rps > idle_rps * 0.6 or (running and rps > 1)
    if running then crank = 0 end
    local starter = crank > 0
    if crank > 0 then crank = crank - 1 end

    local pedal = gear >= 0 and drive or -drive
    local brake = clamp(-pedal, 0, 1)
    pedal = clamp(pedal, 0, 1)
    if shifting > 0 then pedal = 0 end

    -- Idle governor (PI) under the pedal; rev limiter over it.
    local err = idle_rps - rps
    integ = clamp(integ + err * 0.0008, 0, 0.3)
    local gov = clamp(integ + err * 0.03, 0, 0.4)
    local throttle = math.max(gov, pedal)
    throttle = math.min(throttle, clamp((max_rps - 2.5 - rps) * 0.25, 0, 1))
    if starter then throttle = math.max(throttle, crank_thr) end
    if not running and not starter then throttle = 0; integ = 0.03 end

    -- Clutch: follows engine speed between idle and bite (it locks once the wheels catch up),
    -- moves at most 0.05 per tick, and lets go below 90% of idle so the engine never stalls.
    local target = 0
    if shifting > 0 then
        shifting = shifting - 1
    elseif gear ~= 0 and running and rps > idle_rps * 0.9 then
        target = clamp((rps - idle_rps - 0.5) / (bite_rps - idle_rps - 0.5), 0, 1)
        -- Lock once the wheels can carry the engine above idle, or match its speed.
        local out = speed / (6.2832 * radius) * RATIO[gear]
        if out > idle_rps + 0.5 or rps - out < 1.5 then target = 1 end
    end
    clutch = clutch + clamp(target - clutch, -0.05, 0.05)
    if rps < idle_rps * 1.1 or brake > 0 then clutch = 0 end

    local g = GEARS[gear] or NEUTRAL
    output.setNumber(1, throttle)
    output.setNumber(2, throttle * ratio)
    output.setNumber(3, clutch)
    output.setNumber(4, brake)
    output.setNumber(5, steer)
    output.setNumber(6, gear)
    output.setNumber(7, rps)
    output.setBool(1, starter)
    for i = 1, 4 do output.setBool(i + 1, g[i]) end
    output.setBool(6, handbrake)
    output.setBool(7, lights)
    output.setBool(8, true)
    output.setBool(9, running)
end
