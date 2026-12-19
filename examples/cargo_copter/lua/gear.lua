-- Cargo Copter landing gear; README.md, mc/gear.swmc.
-- The hotkey folds the wheel legs up or lets them down (down at spawn). On the ground with the
-- wheels down, W/S and A/D taxi it by tilting the propellers at a low collective; released, the
-- brakes hold it. Taxi over a container with the wheels down, fold them and the frame settles on
-- the container's roof, where the magnets reach it.
local down, lk = true, false

local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end

function onTick()
  local ws, ad = input.getNumber(1), input.getNumber(2)
  local k, landed = input.getBool(1), input.getBool(2)
  if k and not lk then down = not down end
  lk = k
  local up = down and 0 or P("Leg up", 0.25)
  local taxi = landed and down and (math.abs(ws) > 0.05 or math.abs(ad) > 0.05)
  output.setNumber(1, up)
  output.setNumber(2, -up)
  output.setNumber(3, taxi and P("Taxi lift", 0.15) or 0)
  output.setNumber(4, taxi and ws * P("Taxi vector", 0.3) or 0)
  output.setNumber(5, taxi and ad * P("Taxi yaw", 0.2) or 0)
  output.setBool(1, taxi)
  output.setBool(2, landed and not taxi)
  output.setBool(3, down)
end
