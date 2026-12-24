-- Test lookout and radar_decoder Lua scripts together.
-- Simulates the Stormworks input/output API and calls onTick() on both chips.
-- Usage: lua tools/test_lookout.lua
-- Returns exit code 0 (pass) or 1 (fail).

local fail_count = 0
local pass_count = 0

local function check(ok, msg)
    if ok then
        pass_count = pass_count + 1
        io.write("  PASS: ", msg, "\n")
    else
        fail_count = fail_count + 1
        io.write("  FAIL: ", msg, "\n")
    end
end

-- ---------------------------------------------------------------------------
-- Simulated Stormworks API (subset needed by both scripts)
-- ---------------------------------------------------------------------------
local sim = { numbers = {}, bools = {} }

local function reset_api()
    sim.numbers = {}
    sim.bools = {}
end

-- Globals that the inlined scripts expect
input = {}
output = {}
property = {}

function input.getNumber(ch)  return sim.numbers[ch] end
function input.getBool(ch)    return sim.bools[ch] or false end
function output.setNumber(ch, v) sim.numbers[ch] = v end
function output.setBool(ch, v)   sim.bools[ch] = v or false end
function property.getNumber(n) return nil end

-- Compile Lua source and return its onTick function.
local function compile(src)
    local f = assert((loadstring or load)(src))
    f()
    local fn = onTick
    onTick = nil
    return fn
end

-- radar_decoder.lua source
local RADAR_SRC = [[
local FWD_AZIMUTH = 0.06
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
]]

-- lookout.lua source
local LOOKOUT_SRC = [[
local HOLD_TICKS = 20
local HARD_STOP = 65
local CAUTION_MAX = 300
local SELF_FILTER = 2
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
    local raw = 0
    if d < 1e5 then
        if d <= HARD_STOP then
            raw = 1.0
        elseif d < CAUTION_MAX then
            raw = 1.0 - (d - HARD_STOP) / (CAUTION_MAX - HARD_STOP)
        end
    end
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
]]

-- ---------------------------------------------------------------------------
-- Test radar_decoder in isolation (tick only radar, capture its outputs)
-- ---------------------------------------------------------------------------
local function test_radar(label, setup_fn)
    reset_api()
    setup_fn(sim)
    local tick = compile(RADAR_SRC)
    tick()
    return {
        dist  = sim.numbers[1],
        found = sim.bools[1],
    }
end

io.write("=== Radar Decoder ===\n")

do
    local r = test_radar("inactive -> no output", function(s)
        s.bools[32] = false; s.bools[1] = true
        s.numbers[1] = 50;   s.numbers[2] = 0
    end)
    check(r.found == false and (r.dist or 0) == 0, "inactive: no target_found, dist=0")
end

do
    local r = test_radar("no targets -> no output", function(s)
        s.bools[32] = true
    end)
    check(r.found == false and (r.dist or 0) == 0, "no targets: no found, dist=0")
end

do
    local r = test_radar("single forward target at 100m", function(s)
        s.bools[32] = true; s.bools[1] = true
        s.numbers[1] = 100; s.numbers[2] = 0
    end)
    check(r.found == true and r.dist == 100, "forward target: found=true, dist=100")
end

do
    local r = test_radar("target at wide azimuth -> ignored", function(s)
        s.bools[32] = true; s.bools[1] = true
        s.numbers[1] = 30;  s.numbers[2] = 0.2
    end)
    check(r.found == false and (r.dist or 0) == 0, "wide azimuth: no found, dist=0")
end

do
    local r = test_radar("multiple targets, closest forward wins", function(s)
        s.bools[32] = true
        s.bools[1] = true; s.numbers[1] = 200; s.numbers[2] = 0     -- T1 far
        s.bools[2] = true; s.numbers[5] = 80;  s.numbers[6] = 0.02  -- T2 close
        s.bools[3] = true; s.numbers[9] = 50;  s.numbers[10] = 0.1  -- T3 off-axis
    end)
    check(r.found == true and r.dist == 80, "multiple targets: closest forward = 80m")
end

do
    local r = test_radar("target at azimuth limit (0.06) -> accepted", function(s)
        s.bools[32] = true; s.bools[1] = true
        s.numbers[1] = 120; s.numbers[2] = 0.06
    end)
    check(r.found == true and r.dist == 120, "azimuth limit: accepted")
end

do
    local r = test_radar("target beyond azimuth limit (0.061) -> rejected", function(s)
        s.bools[32] = true; s.bools[1] = true
        s.numbers[1] = 120; s.numbers[2] = 0.061
    end)
    check(r.found == false and (r.dist or 0) == 0, "beyond azimuth: rejected")
end

-- ---------------------------------------------------------------------------
-- Test lookout in isolation (set up inputs directly, tick only lookout)
-- The radar_decoder normally feeds radar_dist (ch1) and radar_found (bool1).
-- We set those directly.
-- ---------------------------------------------------------------------------
local function test_lookout(label, setup_fn)
    reset_api()
    setup_fn(sim)
    local tick = compile(LOOKOUT_SRC)
    tick()
    return {
        hazard     = sim.numbers[1],
        radar_lock = sim.bools[1],
        sonar_lock = sim.bools[2],
        diag       = sim.numbers[2],
    }
end

io.write("\n=== Lookout (radar path) ===\n")

do
    local r = test_lookout("inactive -> hazard 0", function(s)
        s.bools[3] = false
    end)
    check(r.hazard == 0, "inactive: hazard=0")
end

do
    local r = test_lookout("50m -> hazard 1.0", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 50
    end)
    check(r.hazard == 1.0, "50m: hazard=1.0")
end

do
    local r = test_lookout("65m -> hazard 1.0", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 65
    end)
    check(r.hazard == 1.0, "65m: hazard=1.0")
end

do
    local r = test_lookout("150m -> proportional hazard", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 150
    end)
    local expected = 1.0 - (150 - 65) / (300 - 65)
    check(math.abs(r.hazard - expected) < 0.01,
          string.format("150m: hazard=%.3f (expected %.3f)", r.hazard, expected))
end

do
    local r = test_lookout("500m -> hazard 0", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 500
    end)
    check(r.hazard == 0, "500m: hazard=0")
end

do
    local r = test_lookout("no radar found -> hazard 0", function(s)
        s.bools[3] = true
    end)
    check(r.hazard == 0, "no radar: hazard=0")
end

-- ---------------------------------------------------------------------------
-- Lookout with sonar
-- ---------------------------------------------------------------------------
io.write("\n=== Lookout (sonar path) ===\n")

do
    local r = test_lookout("sonar 40m -> hazard 1.0", function(s)
        s.bools[3] = true; s.bools[2] = true; s.numbers[2] = 40
    end)
    check(r.hazard == 1.0, "sonar 40m: hazard=1.0")
end

do
    local r = test_lookout("sonar 200m -> proportional hazard", function(s)
        s.bools[3] = true; s.bools[2] = true; s.numbers[2] = 200
    end)
    local expected = 1.0 - (200 - 65) / (300 - 65)
    check(math.abs(r.hazard - expected) < 0.01,
          string.format("sonar 200m: hazard=%.3f", r.hazard))
end

-- ---------------------------------------------------------------------------
-- Lookout combined radar + sonar
-- ---------------------------------------------------------------------------
io.write("\n=== Lookout (combined) ===\n")

do
    local r = test_lookout("radar 100m + sonar 50m -> sonar wins", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 100
        s.bools[2] = true; s.numbers[2] = 50
    end)
    check(r.hazard == 1.0, "sonar closer: hazard=1.0")
    check(r.diag == 50, "sonar closer: diag=50")
end

do
    local r = test_lookout("radar 30m + sonar 200m -> radar wins", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 30
        s.bools[2] = true; s.numbers[2] = 200
    end)
    check(r.hazard == 1.0, "radar closer: hazard=1.0")
    check(r.diag == 30, "radar closer: diag=30")
end

-- ---------------------------------------------------------------------------
-- Self-filter (avoid own-vehicle returns)
-- ---------------------------------------------------------------------------
io.write("\n=== Self-filter ===\n")

do
    local r = test_lookout("radar 1m -> ignored (self-filter)", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 1
    end)
    check(r.hazard == 0 and r.radar_lock == false, "radar 1m: hazard=0, no lock")
end

do
    local r = test_lookout("sonar 1.5m -> ignored (self-filter)", function(s)
        s.bools[3] = true; s.bools[2] = true; s.numbers[2] = 1.5
    end)
    check(r.hazard == 0 and r.sonar_lock == false, "sonar 1.5m: hazard=0, no lock")
end

do
    local r = test_lookout("radar 2.1m -> accepted", function(s)
        s.bools[3] = true; s.bools[1] = true; s.numbers[1] = 2.1
    end)
    check(r.hazard == 1.0 and r.radar_lock == true, "radar 2.1m: hazard=1.0, lock")
end

-- ---------------------------------------------------------------------------
-- Dropout hold: lookout holds hazard when signal briefly drops
-- ---------------------------------------------------------------------------
io.write("\n=== Dropout hold ===\n")

do
    reset_api()
    sim.bools[3] = true; sim.bools[1] = true; sim.numbers[1] = 50
    -- Compile ONCE so module-level hold/hold_age persist between ticks
    local lf = compile(LOOKOUT_SRC)

    -- Tick 1: target present
    lf()
    local t1_hazard = sim.numbers[1]

    -- Tick 2: target drops (keep same closure, just change inputs)
    sim.bools[1] = false
    sim.numbers[1] = 0
    lf()
    local t2_hazard = sim.numbers[1]

    check(t1_hazard == 1.0, "tick 1 (target present): hazard=1.0")
    check(t2_hazard > 0, "tick 2 (dropout): hazard held >0")
end

-- ---------------------------------------------------------------------------
-- Active reset: deactivating clears hazard immediately
-- ---------------------------------------------------------------------------
io.write("\n=== Active reset ===\n")

do
    -- Active with target
    reset_api()
    sim.bools[3] = true; sim.bools[1] = true; sim.numbers[1] = 30
    local lf = compile(LOOKOUT_SRC)
    lf()
    local with_target = sim.numbers[1]

    -- Deactivated (same closure, inputs changed)
    sim.bools[3] = false
    sim.bools[1] = false
    sim.numbers[1] = 0
    lf()
    local inactive = sim.numbers[1]

    check(with_target == 1.0, "active with target: hazard=1.0")
    check(inactive == 0, "deactivated: hazard=0, reset")
end

-- ---------------------------------------------------------------------------
-- Combined pipeline: radar_decoder feeds lookout
-- ---------------------------------------------------------------------------
io.write("\n=== Combined pipeline ===\n")

do
    -- Set up radar composite inputs, tick radar then lookout, check hazard output
    reset_api()
    sim.bools[32] = true         -- radar active
    sim.bools[1] = true          -- target 1 found
    sim.numbers[1] = 50          -- target 1 distance (within hard-stop)
    sim.numbers[2] = 0           -- target 1 azimuth (forward)
    sim.bools[3] = true          -- lookout active (separate wire)

    local rt = compile(RADAR_SRC); rt()
    local lt = compile(LOOKOUT_SRC); lt()
    -- Radar wrote dist=50, found=true to ch1/bool1
    -- Lookout read those as radar_dist=50, radar_found=true
    -- Lookout output hazard, radar_lock, sonar_lock, diag
    check(sim.numbers[1] == 1.0, "pipeline 50m forward: hazard=1.0")
    check(sim.bools[1] == true, "pipeline 50m forward: radar_lock=true")
    check(sim.numbers[2] == 50, "pipeline 50m forward: diag=50")
end

do
    -- Pipeline with far target: proportional hazard
    reset_api()
    sim.bools[32] = true
    sim.bools[1] = true
    sim.numbers[1] = 200
    sim.numbers[2] = 0
    sim.bools[3] = true

    local rt = compile(RADAR_SRC); rt()
    local lt = compile(LOOKOUT_SRC); lt()

    local expected = 1.0 - (200 - 65) / (300 - 65)
    check(math.abs(sim.numbers[1] - expected) < 0.01,
          string.format("pipeline 200m: hazard=%.3f (expected %.3f)", sim.numbers[1], expected))
end

do
    -- Pipeline with target outside forward cone: no hazard
    reset_api()
    sim.bools[32] = true
    sim.bools[1] = true
    sim.numbers[1] = 30
    sim.numbers[2] = 0.2   -- too wide
    sim.bools[3] = true

    local rt = compile(RADAR_SRC); rt()
    local lt = compile(LOOKOUT_SRC); lt()

    check(sim.numbers[1] == 0, "pipeline off-axis 30m: hazard=0 (filtered by radar)")
end

-- ---------------------------------------------------------------------------
-- Summary
-- ---------------------------------------------------------------------------
io.write(string.format("\n=== Results: %d pass, %d fail ===\n", pass_count, fail_count))
if fail_count > 0 then
    io.stderr:write(string.format("FAILED: %d tests\n", fail_count))
    os.exit(1)
else
    os.exit(0)
end
