-- Cargo Copter landing gear and ground drive; README.md, mc/gear.swmc.
-- Wheels down on the ground: it is a car. The wheel motors drive (W/S), both axles steer (A/D,
-- the rear one the other way), the propellers are off and the up arrow is held back. Key 3
-- switches between that and flight: on the ground the propellers run at "Assist lift" for
-- "Assist time" so the legs fold (or unfold) without the copter's weight on them; folded on the
-- ground (on the skids or astride a container) the up arrow takes off. In the air key 3 just
-- moves the legs.
local down, lk, t = true, false, 0

local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end

function onTick()
  local ws, ad, ud = input.getNumber(1), input.getNumber(2), input.getNumber(3)
  local k, landed = input.getBool(1), input.getBool(2)
  if k and not lk then
    down = not down
    if landed then t = P("Assist time", 4) * 60 end
  end
  lk = k
  if t > 0 then t = t - 1 end
  local assist = landed and t > 0
  local drive = landed and down and not assist
  local up = down and 0 or P("Leg up", 0.25)
  local s = drive and ad * P("Steer", 0.5) or 0
  output.setNumber(1, up)
  output.setNumber(2, -up)
  output.setNumber(3, assist and P("Assist lift", 0.18) or 0)
  output.setNumber(4, drive and ws * P("Drive throttle", 1) or 0)
  output.setNumber(5, s)
  output.setNumber(6, -s)
  output.setNumber(7, (drive or assist) and 0 or ud)
  output.setBool(1, assist)
  output.setBool(2, landed and not assist and (not drive or math.abs(ws) < 0.05))
  output.setBool(3, down)
end
