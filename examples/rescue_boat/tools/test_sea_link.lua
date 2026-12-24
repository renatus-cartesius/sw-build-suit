-- The Sea Chart addon (addon/script.lua) and the boat's Link chip (lua/link.lua) together,
-- outside the game: a mock server answers getTile from charts/tiles5103.json, and one boat's
-- dials and keypads carry the requests and the stream.
-- Run from the project folder after tools/build_addon.py: lua tools/test_sea_link.lua
local fails, total = 0, 0
local function check(ok, msg)
    total = total + 1
    if not ok then fails = fails + 1; print("FAIL " .. msg) end
end

local tiles = {}
local js = io.open("charts/tiles5103.json"):read("a")
for file, x, y in js:gmatch('"file": "([^"]+)",%s*"x": (%-?%d+),%s*"y": (%-?%d+)') do
    tiles[tonumber(x) .. "," .. tonumber(y)] = file
end

-- The boat: GPS, goal, dials and keypads, shared by both sides.
local boat = {x = 0, y = 0, dials = {}, keys = {}}
local function translation(x, y, z) return {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1} end

local addonEnv = setmetatable({}, {__index = _G})
addonEnv.matrix = {translation = translation}
addonEnv.server = {
    -- Outside the scanned squares (x -28..-10 km, y -12..+4 km) the tiles are unknown: blocked.
    getTile = function(m)
        local tx, ty = math.floor(m[13] / 1000 + .5), math.floor(m[15] / 1000 + .5)
        if tx < -28 or tx > -10 or ty < -12 or ty > 4 then return {name = "unscanned"}, true end
        return {name = tiles[tx * 1000 .. "," .. ty * 1000] or ""}, true
    end,
    getTileTransform = function(m) return translation(m[13], 0, m[15]), true end,
    getVehicleDial = function(vid, name)
        if vid ~= 7 or boat.dials[name] == nil then return {}, false end
        return {value = boat.dials[name]}, true
    end,
    setVehicleKeypad = function(vid, name, v) if vid == 7 then boat.keys[name] = v end end,
    getVehiclePos = function(vid) return translation(boat.x, 0, boat.y), vid == 7 end,
    getVehicleIDs = function() return {} end,
}
local addon = boat.noAddon and nil or assert(loadfile("addon/script.lua", "t", addonEnv))
addon()

local linkEnv = setmetatable({}, {__index = _G})
local In, Bo, Out = {}, {}, {}
linkEnv.input = {getNumber = function(i) return In[i] or 0 end, getBool = function(i) return Bo[i] or false end}
linkEnv.output = {setNumber = function(i, v) Out[i] = v end}
assert(loadfile("lua/link.lua", "t", linkEnv))()

-- One tick of the boat and the addon. The planner's own frame says "still planning" (-1),
-- so any route Voyage sees comes from the addon.
local withAddon = true
local function tick(goal, choice, active)
    for c = 1, 32 do In[c] = 0 end
    In[3], In[16] = -1, 0
    In[29], In[30], In[31], In[32] = boat.x, boat.y, goal[1], goal[2]
    In[1] = boat.keys["SC value"] or 0
    In[15], Bo[1] = choice or 0, active ~= false
    linkEnv.onTick()
    boat.dials["SC goal x"], boat.dials["SC goal y"], boat.dials["SC request"] = goal[1], goal[2], Out[1]
    if withAddon then addonEnv.onTick() end
end
local function routes()
    local r = {}
    for j = 1, 2 do
        local n = 13 * j - 10
        r[j] = {n = Out[n], len = Out[n + 1], x = Out[n + 2], y = Out[n + 3]}
    end
    return r
end
-- Ask for a route and wait for the addon's answer.
local function ask(x, y, goal)
    boat.x, boat.y = x, y
    tick(goal, 0, false)
    addonEnv.onVehicleLoad(7)
    for t = 1, 3000 do
        tick(goal)
        if Out[3] >= 0 then return routes(), t end
    end
    return routes(), 3000
end

-- 1. Around island_14: two routes, one each side, about 1680 m.
do
    local r, t = ask(-16900, -7000, {-15300, -7000})
    check(r[1].n > 0 and r[2].n > 0, "island_14: two routes")
    check(r[1].len > 1600 and r[1].len < 1800, "island_14: route A length " .. r[1].len)
    check(r[2].len > 1600 and r[2].len < 1800, "island_14: route B length " .. r[2].len)
    check((r[1].y - (-7000)) * (r[2].y - (-7000)) < 0, "island_14: A and B start on opposite sides")
    print(("island_14: %d ticks, A %d wp %.0f m, B %d wp %.0f m"):format(t, r[1].n, r[1].len, r[2].n, r[2].len))
    -- Following A: the first waypoint drops off when reached.
    local n0 = r[1].n
    boat.x, boat.y = r[1].x + 10, r[1].y
    tick({-15300, -7000}, 1)
    check(Out[3] == n0 - 1, "following: reached waypoint not dropped")
end

-- 2. A long route round Isle of Donkk's south side: more legs than the chip's chart allows.
do
    local r, t = ask(-23000, -2500, {-17600, -4200})
    check(r[1].n > 0, "round Donkk: route found")
    print(("round Donkk: %d ticks, A %d wp %.0f m, B %d wp %.0f m"):format(t, r[1].n, r[1].len, r[2].n, r[2].len))
end

-- 3. Behind the railway: no route.
do
    local r = ask(-16900, -7000, {-16000, -500})
    check(r[1].n == 0 and r[2].n == 0, "behind the railway: no route")
end

-- 4. A goal ashore on Donkk: no route.
do
    local r = ask(-16900, -7000, {-20000, -4000})
    check(r[1].n == 0 and r[2].n == 0, "goal ashore: no route")
end

-- 5. Without the addon the Link passes the built-in planner's frame on after a second.
do
    withAddon = false
    boat.keys = {}
    local t0
    tick({-15000, -6000}, 0, false)
    for t = 1, 200 do
        tick({-15000, -6000})
        if Out[3] == -1 and In[3] == -1 and t > 60 then t0 = t; break end
    end
    In[3] = 4
    for c = 1, 32 do In[c] = 0 end
    In[3], In[4], In[5], In[6] = 1, 2100, -15000, -6000
    In[29], In[30], In[31], In[32] = boat.x, boat.y, -15000, -6000
    Bo[1] = true
    for _ = 1, 700 do linkEnv.onTick() end
    check(Out[3] == 1 and Out[4] == 2100 and Out[5] == -15000, "no addon: planner frame not passed on")
end

print(("%d checks, %d failed"):format(total, fails))
os.exit(fails == 0 and 0 or 1)
