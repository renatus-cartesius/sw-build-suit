-- Cargo Copter propeller mixer; channels and behaviour: README.md, mc/mixer.swmc.
-- Propellers in output order LF, RF, LR, RR at x = +-16, z = +-13 voxels. Pitch and roll moments
-- come from differential collective; the forward push and yaw from tilting the propellers on
-- their servos (axis along x): a common tilt pushes forward, opposite tilts left and right turn.
local FX = { -0.8, 0.8, -0.8, 0.8 }  -- roll share (right side positive)
local FZ = { 1, 1, -1, -1 }  -- pitch share (front positive)
local SIDE = { 1, -1, 1, -1 }        -- servo sign: right servos face the other way
local TAU = 6.2832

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
  local s, mv = clamp(P("Vector share", 0.5), 0, 0.9), P("Max vector", 0.4)
  local f, vc, yv, cA, cB = 0, 0, 0, 0, 0
  if not landed then
    f = g(1)
    -- Part of the forward tilt target is made by the propellers' tilt, the rest by the frame's.
    vc = s * g(2)
    yv = g(4) * P("Yaw vector", 0.5)
    -- Fast tilt loop: PD towards the targets; A > 0 nose down, B < 0 right side down.
    -- The integral holds an off-centre load (a container hung askew) and the propellers'
    -- torque; "Vector trim" cancels the pitch moment of the tilted propellers' push.
    local kp, kd, ki = P("Tilt P", 0.1), P("Tilt D", 0.2), P("Tilt I", 0.05) / 60
    local eA, eB = g(5) - (1 - s) * g(2), g(6) - g(3)
    iA, iB = clamp(iA + eA * ki, -0.08, 0.08), clamp(iB + eB * ki, -0.08, 0.08)
    cA = lead(1, kp * eA + kd * g(7)) + iA + vc * P("Vector trim", 0)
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
  -- Servo targets (turns). Left servos tilt forward for a right turn, right servos back. The
  -- Velocity Pivots get a speed: gain x (target - their Current Rotation); landed, they hold 0.
  local vl, vr = clamp(vc + yv, -mv, mv), clamp(vc - yv, -mv, mv)
  local sg, kv = P("Vector sign", 1) / TAU, P("Vector gain", 10)
  for i, d in ipairs({ vl, vr, vl, vr }) do
    local t = on and d * SIDE[i] * sg or 0
    output.setNumber(4 + i, clamp(kv * ((t - g(8 + i) + 0.5) % 1 - 0.5), -1, 1))
  end
  output.setNumber(9, on and P("Motor throttle", 1) or 0)
  output.setNumber(10, on and vl or 0)
  output.setNumber(11, on and vr or 0)
end
