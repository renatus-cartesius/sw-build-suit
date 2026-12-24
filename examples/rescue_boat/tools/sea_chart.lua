-- Sea Chart addon: world water chart and route planner for boats.
-- tools/build_addon.py embeds the tile masks (MASKS) and writes addon/script.lua.
--
-- Chart: the game's tiles sit on a 1000 m grid. server.getTile names the tile at each square
-- (an empty name is open ocean); MASKS holds each tile type's obstacles (land and the shallowest
-- water band, from the game's map geometry) as 20 x 20 cells of 50 m, south row first.
-- A 100 m chart cell is water when no obstacle lies within 50 m of it.
--
-- Planning: A* over chart cells (8 directions, no corner cutting), spread over ticks. Route B
-- passes the land on the other side of route A: a wall from the shore through A's turn
-- furthest from the straight line closes A's side for a second search. B is dropped when it is
-- more than twice as long as A. Berths and goals inside the shore margin connect to the nearest
-- water cell within 400 m.

SC = {}
local F, A = math.floor, math.abs

SC.decoded = {}
SC.tiles = {}
SC.cells = {}
SC.CELL = 100

-- MASKS[name] is run-length coded: characters 35-126 without the backslash are run lengths of
-- alternating water / obstacle cells, starting with water; 90 adds 90 without switching.
function SC.mask(name)
    local m = SC.decoded[name]
    if m then return m end
    local s = MASKS[name]
    m = {}
    if s then
        local n, f = 0, false
        for i = 1, #s do
            local v = s:byte(i) - 35
            if v > 56 then v = v - 1 end
            for _ = 1, v do m[n] = f; n = n + 1 end
            if v < 90 then f = not f end
        end
    else
        m.unknown = true
    end
    SC.decoded[name] = m
    return m
end

-- Tile at square (tx, tz): mask, and the tile's rotation (cos, sin) from its transform.
function SC.tile(tx, tz)
    local key = tx * 4096 + tz
    local t = SC.tiles[key]
    if t then return t end
    local data, ok = server.getTile(matrix.translation(tx * 1000, 0, tz * 1000))
    local name = ok and data and data.name or ""
    t = {name = name, c = 1, s = 0}
    if name ~= "" then
        t.m = SC.mask(name)
        local m, found = server.getTileTransform(matrix.translation(tx * 1000, 0, tz * 1000), name, 100)
        if found then t.c, t.s = m[1], m[3] end
    end
    SC.tiles[key] = t
    return t
end

-- Obstacle at a world point (x, z). Unknown named tiles are obstacles.
function SC.blocked(x, z)
    local tx, tz = F((x + 500) / 1000), F((z + 500) / 1000)
    local t = SC.tile(tx, tz)
    if t.name == "" then return false end
    local m = t.m
    if m.unknown then return true end
    local lx, lz = x - tx * 1000, z - tz * 1000
    -- World to tile frame: rotate by the inverse of the tile's rotation.
    local u, v = t.c * lx + t.s * lz, -t.s * lx + t.c * lz
    local i, j = F((u + 500) / 50), F((v + 500) / 50)
    if i < 0 or i > 19 or j < 0 or j > 19 then return false end
    return m[j * 20 + i]
end

-- Chart cells are keyed by integer (i, j) of 100 m squares packed into one number.
local K = 2 ^ 21
function SC.key(i, j) return (i + K / 2) * K + (j + K / 2) end
function SC.ij(k) return F(k / K) - K / 2, k % K - K / 2 end
function SC.cell(x, z) return SC.key(F(x / 100), F(z / 100)) end
function SC.ctr(k)
    local i, j = SC.ij(k)
    return {i * 100 + 50, j * 100 + 50}
end

-- Water: no obstacle in the 200 m square around the cell (50 m samples, 25 m inside each).
function SC.water(k)
    local w = SC.cells[k]
    if w ~= nil then return w end
    local i, j = SC.ij(k)
    w = true
    for a = -1, 2 do
        for b = -1, 2 do
            if SC.blocked(i * 100 + a * 50 + 25, j * 100 + b * 50 + 25) then w = false; break end
        end
        if not w then break end
    end
    SC.cells[k] = w
    return w
end

-- Straight leg in water: samples every 25 m.
function SC.clear(x, z, X, Z, wall)
    local n = F(((X - x) ^ 2 + (Z - z) ^ 2) ^ .5 / 25) + 1
    for i = 0, n do
        local k = SC.cell(x + (X - x) * i / n, z + (Z - z) * i / n)
        if not SC.water(k) or wall and wall[k] then return false end
    end
    return true
end

function SC.snap(x, z)
    local k = SC.cell(x, z)
    if SC.water(k) then return k end
    local best, d
    for a = -4, 4 do
        for b = -4, 4 do
            local n = SC.cell(x + a * 100, z + b * 100)
            if SC.water(n) then
                local p = SC.ctr(n)
                local q = (p[1] - x) ^ 2 + (p[2] - z) ^ 2
                if not d or q < d then best, d = n, q end
            end
        end
    end
    return best
end

local function push(h, e)
    local i = #h + 1
    while i > 1 and h[F(i / 2)][1] > e[1] do h[i] = h[F(i / 2)]; i = F(i / 2) end
    h[i] = e
end
local function pop(h)
    local r, l = h[1], table.remove(h)
    local n, i = #h, 1
    if n > 0 then
        while 2 * i <= n do
            local c = 2 * i
            if c < n and h[c + 1][1] < h[c][1] then c = c + 1 end
            if h[c][1] >= l[1] then break end
            h[i] = h[c]; i = c
        end
        h[i] = l
    end
    return r
end

-- A search from cell s to cell t; wall is a set of cells closed for route B.
function SC.search(s, t, wall)
    return {s = s, t = t, wall = wall or {}, g = {[s] = 0}, w = {}, h = {{0, s, 0}}, n = 0}
end

-- Expand up to `budget` cells. Returns true when done (found or exhausted or over `limit`).
function SC.step(J, budget, limit)
    local g, w, h, wall = J.g, J.w, J.h, J.wall
    local ti, tj = SC.ij(J.t)
    local function open(k) return SC.water(k) and not wall[k] end
    for _ = 1, budget do
        local e = pop(h)
        if not e then return true end
        local k = e[2]
        if k == J.t then J.found = true; return true end
        J.n = J.n + 1
        if J.n > limit then return true end
        if e[3] <= g[k] then
            for a = -1, 1 do
                for b = -1, 1 do
                    if a ~= 0 or b ~= 0 then
                        local m = k + a * K + b
                        local d = g[k] + ((a == 0 or b == 0) and 1 or 1.4142)
                        if (not g[m] or d < g[m]) and open(m)
                            and (a == 0 or b == 0 or open(k + a * K) and open(k + b)) then
                            local i, j = SC.ij(m)
                            local u, v = A(i - ti), A(j - tj)
                            g[m], w[m] = d, k
                            push(h, {d + u + v - .5858 * math.min(u, v), m, d})
                        end
                    end
                end
            end
        end
    end
    return false
end

-- Waypoints of a finished search from (x, z) to (X, Z): legs as long as the water stays clear,
-- then turns dropped where their neighbours see each other. Ends exactly at the goal.
function SC.route(J, x, z, X, Z)
    if not J.found then return nil end
    local P, r, t = {}, {}, J.t
    while t do table.insert(P, 1, SC.ctr(t)); t = J.w[t] end
    local u, v = x, z
    local startIn = SC.water(SC.cell(x, z))
    if not startIn then r[1] = P[1]; u, v = P[1][1], P[1][2] end
    local goalIn = SC.water(SC.cell(X, Z))
    if goalIn then P[#P] = {X, Z} end
    local i = 1
    while i < #P do
        local j = i + 1
        while j < #P and SC.clear(u, v, P[j + 1][1], P[j + 1][2], J.wall) do j = j + 1 end
        r[#r + 1] = P[j]; u, v = P[j][1], P[j][2]; i = j
    end
    if not goalIn then r[#r + 1] = {X, Z} end
    i = #r - 1
    while i > 0 do
        local p = r[i - 1] or {x, z}
        if (i > 1 or startIn) and SC.clear(p[1], p[2], r[i + 1][1], r[i + 1][2], J.wall) then
            table.remove(r, i)
        end
        i = i - 1
    end
    return r
end

function SC.length(x, z, r)
    local m = 0
    for _, p in ipairs(r) do m = m + ((p[1] - x) ^ 2 + (p[2] - z) ^ 2) ^ .5; x, z = p[1], p[2] end
    return m
end

-- Wall for route B through route A's turn furthest from the straight line.
function SC.wall(x, z, X, Z, r, s, t, reach)
    local a, b = X - x, Z - z
    local L = (a * a + b * b) ^ .5 + 1
    local m, p = 0, nil
    for _, c in ipairs(r) do
        local d = ((c[1] - x) * b - (c[2] - z) * a) / L
        if A(d) > A(m) and (c[1] ~= X or c[2] ~= Z) then m, p = d, c end
    end
    local k = {}
    if not p then return nil end
    local sg = m > 0 and 1 or -1
    local u, v = b / L * sg, -a / L * sg
    for e = -1, 1, 2 do
        for i = 0, F(reach / 25) do
            local n = SC.cell(p[1] + u * e * i * 25, p[2] + v * e * i * 25)
            if e < 0 and not SC.water(n) then break end
            if n ~= s and n ~= t then k[n] = true end
        end
    end
    return k
end

-- A planning job for one request: both routes, step by step. plan.state: "busy", "done".
function SC.plan(x, z, X, Z, opts)
    opts = opts or {}
    local P = {x = x, z = z, X = X, Z = Z, routes = {}, state = "busy",
        budget = opts.budget or 2000, limit = opts.limit or 400000, reach = opts.reach or 40000}
    P.s, P.t = SC.snap(x, z), SC.snap(X, Z)
    if not P.s or not P.t then
        P.state, P.reason = "done", not P.s and "start" or "goal"
        return P
    end
    P.job = SC.search(P.s, P.t)
    return P
end

function SC.tick(P)
    if P.state ~= "busy" then return P end
    if not SC.step(P.job, P.budget, P.limit) then return P end
    local r = SC.route(P.job, P.x, P.z, P.X, P.Z)
    if #P.routes == 0 then
        if not r then
            P.state, P.reason = "done", P.job.n > P.limit and "far" or "basin"
            return P
        end
        P.routes[1] = r
        local wall = #r > 1 and SC.wall(P.x, P.z, P.X, P.Z, r, P.s, P.t, P.reach)
        if wall then P.job = SC.search(P.s, P.t, wall) else P.state = "done" end
    else
        if r and SC.length(P.x, P.z, r) < 2 * SC.length(P.x, P.z, P.routes[1]) then P.routes[2] = r end
        P.state = "done"
    end
    return P
end
