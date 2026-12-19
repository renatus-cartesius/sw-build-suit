-- Cargo Copter propeller mixer; channels and behaviour: README.md, mc/mixer.swmc.
-- Propellers in output order LF, RF, LR, RR at x = +-16, z = +-13 voxels, fixed to the frame.
-- Pitch and roll moments come from differential collective; yaw from two pairs of side fans
-- (nose right + tail left turns right, the other pair left).
local FX = { -0.8, 0.8, -0.8, 0.8 }  -- roll share (right side positive)
local FZ = { 1, 1, -1, -1 }  -- pitch share (front positive)

local function clamp(x, a, b) return math.max(a, math.min(b, x)) end
local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end
-- Lead filter (1 + T s) / (1 + F s): pushes the command ahead of the blade-pitch lag.
local lp, iA, iB = { 0, 0 }, 0, 0
local function lead(i, x)
  local T, F = P("Lead", 0.3), P("Lead filter", 0.1)
  lp[i] = lp[i] + (x - lp[i]) * (1 / 60) / F
  return x + (T / F) * (x - lp[i])
end

function onTick()
  local g = input.getNumber
  local landed = input.getBool(1)
  local f, cA, cB, y = 0, 0, 0, 0
  if not landed then
    f, y = g(1), g(4)
    -- Fast tilt loop: PD towards the targets; A > 0 nose down, B < 0 right side down.
    -- The integral holds an off-centre load (a container hung askew).
    local kp, kd, ki = P("Tilt P", 0.1), P("Tilt D", 0.2), P("Tilt I", 0.05) / 60
    local eA, eB = g(5) - g(2), g(6) - g(3)
    iA, iB = clamp(iA + eA * ki, -0.08, 0.08), clamp(iB + eB * ki, -0.08, 0.08)
    cA = lead(1, kp * eA + kd * g(7)) + iA
    cB = lead(2, kp * eB + kd * g(8)) + iB
  else
    iA, iB = 0, 0
  end
  local on = not landed
  -- Collectives: thrust is linear in blade pitch. The loops work in thrust units where 1 is
  -- about 24 kN per propeller; "Collective scale" maps them onto the real propellers (the game's
  -- give about 70 kN at full collective). A small floor keeps every propeller answering.
  local k = P("Collective scale", 0.35)
  for i = 1, 4 do
    output.setNumber(i, on and clamp(k * (f + cA * FZ[i] - cB * FX[i]), 0.01, 1) or 0)
  end
  output.setNumber(5, on and P("Motor throttle", 1) or 0)
  -- Yaw fans: both pairs idle at "Yaw fan bias" in flight (their pushes cancel), so they answer
  -- at once and nearly linearly; a right turn (y > 0) speeds the right-turn pair up and slows
  -- the other.
  local u, b = y * P("Yaw fan gain", 1) * P("Yaw fan sign", 1), on and P("Yaw fan bias", 0.5) or 0
  output.setNumber(6, on and clamp(b + u, 0, 1) or 0)
  output.setNumber(7, on and clamp(b - u, 0, 1) or 0)
end
