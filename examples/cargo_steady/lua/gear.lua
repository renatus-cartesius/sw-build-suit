-- Cargo Copter ground drive and magnet arms; README.md, mc/gear.swmc.
-- Landed it drives like a car: the wheel motors (W/S), both axles steering (A/D, the rear one the
-- other way), brakes when W/S are released. Key 3 lowers the magnet arms (straight down: the
-- magnets reach a container's roof while the copter stands on its wheels) or raises them a
-- quarter turn outwards. Each arm is a Velocity Pivot: speed = gain x angle error, limited.
local low, lk = false, false
local SIDE = { -1, 1, -1, 1 }  -- left arms swing out one way, right arms the other

local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end

function onTick()
  local ws, ad = input.getNumber(1), input.getNumber(2)
  local k, landed = input.getBool(1), input.getBool(2)
  if k and not lk then low = not low end
  lk = k
  local s = landed and ad * P("Steer", 0.5) or 0
  output.setNumber(1, landed and ws * P("Drive throttle", 1) or 0)
  output.setNumber(2, s)
  output.setNumber(3, -s)
  local up, g = low and 0 or P("Arm up", 0.25), P("Arm gain", 12)
  for i = 1, 4 do
    local e = (up * SIDE[i] - input.getNumber(2 + i) + 0.5) % 1 - 0.5
    output.setNumber(3 + i, math.max(-1, math.min(1, g * e)))
  end
  output.setBool(1, landed and math.abs(ws) < 0.05)
  output.setBool(2, low)
end
