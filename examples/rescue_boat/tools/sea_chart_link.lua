
-- Link to the boats.
-- A boat takes part when it has the dials "SC goal x", "SC goal y" and "SC request" and the
-- keypad "SC value". It changes "SC request" for each new plan (the game's dial
-- reading of it is not exact, so only a change counts). The addon plans from the boat's position
-- to the goal and streams the answer through the one keypad, every other tick a marker
-- (MARK - index; MARK alone while planning) then the number (two keypads do not change on the
-- same tick in the vehicle): index 1 the request reading,
-- 2 and 3 the waypoint counts of routes A and B (0 and 0 with no route; index 4 then gives the
-- reason: -1 start, -2 goal off the water, -3 cut off, -4 too far), 4 and 5 their lengths in
-- metres, 6 and 7 the goal planned for, then A's waypoints as x, y pairs, then B's. The stream
-- runs twice, then index 0. Routes are cut at MAXWP waypoints.

MAXWP = 30
MARK = -10000000
SCL = {boats = {}, tick = 0}

local function dial(vid, name)
    local d, ok = server.getVehicleDial(vid, name)
    if not ok or type(d) ~= "table" then return nil end
    return d.value or d[1]
end

function SCL.watch(vid)
    if dial(vid, "SC request") ~= nil then
        SCL.boats[vid] = SCL.boats[vid] or {req = dial(vid, "SC request")}
    end
end

function onVehicleLoad(vid) SCL.watch(vid) end
function onVehicleUnload(vid) SCL.boats[vid] = nil end
function onVehicleDespawn(vid) SCL.boats[vid] = nil end

function onVehicleSpawn(vid) SCL.watch(vid) end

-- "?seachart" in chat: how many boats the addon serves and their last request.
function onCustomCommand(full, peer, admin, auth, command)
    if command ~= "?seachart" then return end
    local n, s = 0, ""
    for vid, b in pairs(SCL.boats) do
        n = n + 1
        s = s .. " #" .. vid .. " request " .. tostring(b.req) .. (b.plan and " planning" or "")
    end
    server.announce("Sea Chart", n .. " boats" .. s, peer)
end

local REASON = {start = -1, goal = -2, basin = -3, far = -4}

function SCL.stream(b, P)
    local A, B = P.routes[1] or {}, P.routes[2] or {}
    local q = {b.req, math.min(#A, MAXWP), math.min(#B, MAXWP)}
    if #A == 0 then
        q[4], q[5] = REASON[P.reason] or -3, 0
    else
        q[4] = SC.length(P.x, P.z, A)
        q[5] = #B > 0 and SC.length(P.x, P.z, B) or 0
    end
    q[6], q[7] = P.X, P.Z
    for _, r in ipairs({A, B}) do
        for i = 1, math.min(#r, MAXWP) do q[#q + 1] = r[i][1]; q[#q + 1] = r[i][2] end
    end
    b.q, b.qi, b.pass, b.half = q, 1, 1, false
end

function onTick()
    SCL.tick = SCL.tick + 1
    for vid, b in pairs(SCL.boats) do
        -- New request: plan from the boat's position.
        if SCL.tick % 10 == 0 then
            local req = dial(vid, "SC request")
            if req == nil then
                SCL.boats[vid] = nil
            elseif req ~= b.req then
                local m, ok = server.getVehiclePos(vid)
                if ok then
                    b.req = req
                    b.plan = SC.plan(m[13], m[15], dial(vid, "SC goal x"), dial(vid, "SC goal y"))
                    b.q = nil
                end
            end
        end
        if b.plan then
            SC.tick(b.plan)
            if SCL.tick % 2 == 0 then server.setVehicleKeypad(vid, "SC value", MARK) end
            if b.plan.state == "done" then SCL.stream(b, b.plan); b.plan = nil end
        -- Stream the answer: marker, number, every other tick, twice over.
        elseif b.q and SCL.tick % 2 == 0 then
            if b.qi > #b.q then
                b.qi, b.pass = 1, b.pass + 1
                if b.pass > 2 then b.q = nil; server.setVehicleKeypad(vid, "SC value", 0) end
            end
            if b.q then
                if b.half then
                    server.setVehicleKeypad(vid, "SC value", b.q[b.qi])
                    b.qi = b.qi + 1
                else
                    server.setVehicleKeypad(vid, "SC value", MARK - b.qi)
                end
                b.half = not b.half
            end
        end
    end
end
