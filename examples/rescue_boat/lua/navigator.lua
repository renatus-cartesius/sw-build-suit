-- Navigator (autopilot); channels and behaviour: README.md, mc/navigator.swmc.
active, arrived, homing, hx, hy, tx, ty, lap, lhome, lastc, age, grace, integ = false, false, false, nil, nil, 0, 0, false, false, nil, 0, 0, 0

local function prop(n, d)
    local v = property.getNumber(n)
    if v == nil or v ~= v or v == 0 then return d end
    return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end
local function wrap(a) return (a + 0.5) % 1 - 0.5 end

function onTick()
    local x, y, c = input.getNumber(1), input.getNumber(2), input.getNumber(3)
    local ws, ad = input.getNumber(6), input.getNumber(7)
    local ap, home = input.getBool(1), input.getBool(2)
    age = age + 1
    -- Home: where it was after the first second afloat.
    if hx == nil and age > 60 then hx, hy = x, y end
    -- Voyage handles key 2 during preview. Otherwise it arms or cancels navigation.
    if ap and not lap and (not active or input.getNumber(10) ~= 4 and input.getNumber(10) ~= 1) then active, homing, grace = not active, false, 60 end
    if home and not lhome and hx ~= nil then active, homing, grace = true, true, 60 end
    -- The keypad target is followed live (it can be corrected under way).
    local oldX,oldY=tx,ty
    if homing then tx, ty = hx, hy else tx, ty = input.getNumber(4), input.getNumber(5) end
    if tx~=oldX or ty~=oldY then arrived,integ=false,0 end
    lap, lhome = ap, home
    -- The helm or throttle taken by hand hands control back to the captain (not in the first
    -- second, while the keys that engaged it are let go).
    if grace > 0 then grace = grace - 1
    elseif math.abs(ws) > 0.3 or math.abs(ad) > 0.3 then active = false end

    -- Heading clockwise from north (the compass is left-positive; in game the sensor reads a
    -- quarter turn off: "Compass offset"), bearing to the target, and the yaw rate.
    local hdg = wrap(-c - prop("Compass offset", 0.25))
    local rate = lastc and wrap(hdg - lastc) * 60 or 0
    lastc = hdg
    local fx, fy = tx - x, ty - y
    local dist = math.sqrt(fx * fx + fy * fy)
    -- Steer to the planner's active waypoint; all navigation outputs stay on the final goal.
    local dx, dy = input.getNumber(8) - x, input.getNumber(9) - y
    -- The planner sends a far sentinel waypoint when it is scanning or the goal is unreachable.
    local hold = input.getNumber(10) ~= 5 or dx > 1e8 or tx~=oldX or ty~=oldY
    local err = wrap(math.atan(dx, dy) / (2 * math.pi) - hdg)

    local r = prop("Arrive radius", 25)
    if not active then
        arrived = false
    elseif dist < r then
        arrived = true
    elseif dist > 2 * r then
        arrived = false
    end
    local thr, steer = 0, 0
    if active and not arrived and not hold then
        thr = clamp(dist / prop("Slow distance", 120), prop("Min throttle", 0.3), 1)
        thr = thr * clamp(1 - math.abs(err) * 4, 0.25, 1)
        -- PI on the heading error (the integral trims out a steady pull to one side).
        integ = clamp(integ + err * prop("Heading integral", 0.5) / 60, -0.4, 0.4)
        steer = clamp(err * prop("Heading gain", 6) + integ - rate * prop("Yaw damping", 3), -1, 1)
    else
        integ = 0
    end
    output.setNumber(1, thr)
    output.setNumber(2, steer)
    output.setNumber(3, dist)
    output.setNumber(4, err)
    output.setBool(1, active)
    output.setBool(2, arrived)
    -- For the chart and telemetry screens.
    output.setNumber(5, hdg)
    output.setNumber(6, hx or x)
    output.setNumber(7, hy or y)
    output.setNumber(8, tx)
    output.setNumber(9, ty)
    output.setBool(3, homing)
end
