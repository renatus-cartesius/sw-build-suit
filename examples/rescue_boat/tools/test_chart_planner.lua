-- Checks lua/planner.lua (the chart planner) on the seed 5103 chart, outside the game.
-- Run from the project folder: lua tools/test_chart_planner.lua [random pairs, default 300]
local N, Bo, O = {}, {}, {}
input = {getNumber = function(i) return N[i] or 0 end, getBool = function(i) return Bo[i] or false end}
output = {setNumber = function(i, v) O[i] = v end, setBool = function() end}
property = {getNumber = function() return 0 end}
dofile("lua/planner.lua")
-- The packed chip shortens names (tools/build_chart.py RENAME).
local cell, ctr, snap = cl, ct, sn

-- Independent land check: the 50 m land and shallow-band raster, without the 50 m margin.
local land, lw, lh, lx0, ly0 = {}, 0, 0, 0, 0
do
    local j = 0
    for l in io.lines("charts/donkk5103_land.txt") do
        if l:sub(1, 2) == "# " then
            lx0, ly0 = tonumber(l:match("x0=(%-?%d+)")), tonumber(l:match("y0=(%-?%d+)"))
            lw, lh = tonumber(l:match("w=(%d+)")), tonumber(l:match("h=(%d+)"))
        else
            for i = 1, #l do land[j * lw + i - 1] = l:sub(i, i) == "#" end
            j = j + 1
        end
    end
end
local function onLand(x, y)
    local i, j = math.floor((x - lx0) / 50), math.floor((y - ly0) / 50)
    if i < 0 or j < 0 or i >= lw or j >= lh then return true end
    return land[j * lw + i]
end
local function legDry(x, y, X, Y)
    local n = math.max(1, math.ceil(((X - x) ^ 2 + (Y - y) ^ 2) ^ .5 / 10))
    for i = 0, n do if onLand(x + (X - x) * i / n, y + (Y - y) * i / n) then return false end end
    return true
end

local fails, total = 0, 0
local function check(ok, msg)
    total = total + 1
    if not ok then fails = fails + 1; print("FAIL " .. msg) end
end

-- Plan from (x,y) to (X,Y); returns both routes as point lists and the ticks it took.
local function plan(x, y, X, Y)
    Bo[1] = false; onTick()
    N[1], N[2], N[4], N[5], N[11], Bo[1] = x, y, X, Y, 0, true
    for t = 1, 600 do
        onTick()
        if O[3] >= 0 then
            local r = {}
            for k = 1, 2 do
                local base, pts = k * 13 - 10, {}
                -- The frame shows the next five waypoints; the whole route is in the chip.
                local full = R[k] or {}
                for i = 1, O[base] do pts[i] = full[i] end
                for i = 1, math.min(5, O[base]) do
                    check(O[base + 2 * i] == full[i][1] and O[base + 2 * i + 1] == full[i][2], "frame waypoint " .. i)
                end
                r[k] = pts
                r[k].n = O[base]
                r[k].len = O[base + 1]
            end
            return r, t
        end
    end
    return nil, 600
end
local function len(x, y, r)
    local m = 0
    for _, p in ipairs(r) do m = m + ((p[1] - x) ^ 2 + (p[2] - y) ^ 2) ^ .5; x, y = p[1], p[2] end
    return m
end
-- Routes in the chart are full routes: ending at the goal, every leg dry, the length right.
local function valid(name, x, y, X, Y, r)
    if r.n == 0 then return end
    check(math.abs(len(x, y, r) - r.len) < 1, name .. ": length " .. r.len)
    local last = r[#r]
    check(last and last[1] == X and last[2] == Y, name .. ": does not end at the goal")
    local u, v = x, y
    for i, p in ipairs(r) do
        -- The first leg may leave a berth inside the margin; later legs keep to charted water.
        if i > 1 or z[cell(x, y)] then check(legDry(u, v, p[1], p[2]), name .. ": leg " .. i .. " crosses land") end
        u, v = p[1], p[2]
    end
end

-- Water connectivity of the chart itself (same moves as the planner).
local comp = {}
do
    local id = 0
    for s = 0, W * H - 1 do
        if z[s] and not comp[s] then
            id = id + 1
            local q, h = {s}, 1
            comp[s] = id
            while h <= #q do
                local i = q[h]; h = h + 1
                for a = -1, 1 do for b = -W, W, W do
                    local j = i + a + b
                    if j ~= i and z[j] and not comp[j] and (a * b == 0 or z[i + a] and z[i + b]) then
                        comp[j] = id; q[#q + 1] = j
                    end
                end end
            end
        end
    end
    print(("chart: %d water basins"):format(id))
end

-- 1. Named cases around Isle of Donkk.
local cases = {
    {"west to east of Donkk", -22500, -3500, -17600, -4200, true},
    {"south channel west to east", -23000, -6500, -14000, -6500, true},
    {"north basin, behind the railway", -22000, -500, -16000, -500, false},
    {"goal on Donkk's high ground", -22500, -3500, -20000, -4000, false},
    {"goal off the chart", -22500, -3500, -30000, -4000, false},
}
for _, c in ipairs(cases) do
    local r, t = plan(c[2], c[3], c[4], c[5])
    local found = r and r[1].n > 0
    check(found == c[6], c[1] .. (found and ": route found" or ": no route"))
    if r then
        valid(c[1] .. " A", c[2], c[3], c[4], c[5], r[1])
        valid(c[1] .. " B", c[2], c[3], c[4], c[5], r[2])
        print(("%-34s %3d ticks  A %d wp %5.0f m   B %d wp %5.0f m"):format(c[1], t, r[1].n,
            len(c[2], c[3], r[1]), r[2].n, len(c[2], c[3], r[2])))
    end
end

-- 2. Two sides of an obstacle: the loop out along route A and back along route B encloses land.
-- Routes on the same side of everything enclose only water.
local function encloses(x, y, A, B)
    local poly = {{x, y}}
    for _, p in ipairs(A) do poly[#poly + 1] = p end
    for i = #B - 1, 1, -1 do poly[#poly + 1] = B[i] end
    local x0, x1, y0, y1 = 1e9, -1e9, 1e9, -1e9
    for _, p in ipairs(poly) do
        x0, x1, y0, y1 = math.min(x0, p[1]), math.max(x1, p[1]), math.min(y0, p[2]), math.max(y1, p[2])
    end
    for py = y0, y1, 50 do
        for px = x0, x1, 50 do
            if onLand(px, py) then
                local inside, j = false, #poly
                for i = 1, #poly do
                    local a, b = poly[i], poly[j]
                    if (a[2] > py) ~= (b[2] > py) and px < (b[1] - a[1]) * (py - a[2]) / (b[2] - a[2]) + a[1] then
                        inside = not inside
                    end
                    j = i
                end
                if inside then return true end
            end
        end
    end
    return false
end
local twoSides = 0
local function sides(name, x, y, X, Y, r)
    if r[1].n > 0 and r[2].n > 0 then
        twoSides = twoSides + 1
        check(encloses(x, y, r[1], r[2]), name .. ": routes A and B pass the land on the same side")
    end
end
-- Around island_14 west of the railway: both sides are open water.
do
    local x, y, X, Y = -17500, -7000, -15000, -7000
    local r = plan(x, y, X, Y)
    check(r and r[1].n > 0 and r[2].n > 0, "around island_14: two routes")
    if r then
        sides("around island_14", x, y, X, Y, r)
        print(("%-34s A %d wp %5.0f m   B %d wp %5.0f m"):format("around island_14", r[1].n, len(x, y, r[1]), r[2].n, len(x, y, r[2])))
    end
end

-- 3. Random pairs of water points: a route exactly when the chart connects them.
math.randomseed(5103)
local pairs_n = tonumber(arg and arg[1]) or 300
local over6, worst, ticks, lost = 0, 0, 0, 0
local function randomWater()
    while true do
        local n = math.random(0, W * H - 1)
        if z[n] then local p = ctr(n); return p[1] + math.random(-40, 40), p[2] + math.random(-40, 40), n end
    end
end
for k = 1, pairs_n do
    local x, y, s = randomWater()
    local X, Y, t = randomWater()
    local r, tk = plan(x, y, X, Y)
    ticks = math.max(ticks, tk)
    local want = comp[s] == comp[t]
    if not r then check(false, "pair " .. k .. ": planning did not finish")
    else
        if (r[1].n > 0) ~= want then
            lost = lost + 1
            check(false, ("pair %d: route %s for %d,%d -> %d,%d"):format(k, want and "missing" or "between basins", x, y, X, Y))
        end
        for j = 1, 2 do if r[j].n > 5 then over6 = over6 + 1 end; worst = math.max(worst, r[j].n) end
        valid("pair " .. k .. " A", x, y, X, Y, r[1])
        valid("pair " .. k .. " B", x, y, X, Y, r[2])
        sides("pair " .. k, x, y, X, Y, r)
    end
end
print(("random: %d pairs, at most %d ticks to plan, at most %d waypoints, %d over five, %d wrong, %d with two routes")
    :format(pairs_n, ticks, worst, over6, lost, twoSides))

-- 4. Leaving a berth: a boat inside the shore margin starts with the nearest water cell.
do
    local bx, by
    for n = 0, W * H - 1 do
        local p = ctr(n)
        if not z[n] and not onLand(p[1], p[2]) and snap(p[1], p[2]) and comp[snap(p[1], p[2])] == comp[cell(-23000, -6500)] then
            bx, by = p[1], p[2]; break
        end
    end
    local r = plan(bx, by, -23000, -6500)
    check(r and r[1].n > 0, "berth: no route out")
    if r and r[1].n > 0 then
        check(z[cell(r[1][1][1], r[1][1][2])], "berth: first waypoint is not charted water")
    end
end

-- 5. Following route A: a reached waypoint drops off, a new goal starts a new plan.
do
    local r = plan(-22500, -3500, -17600, -4200)
    local n0 = r[1].n
    N[11] = 1
    N[1], N[2] = r[1][1][1] + 10, r[1][1][2]
    onTick()
    check(O[3] == n0 - 1, "following: reached waypoint not dropped")
    N[4] = -16000
    onTick()
    check(O[3] == -1, "new goal: not replanning")
end

print(("%d checks, %d failed"):format(total, fails))
os.exit(fails == 0 and 0 or 1)
