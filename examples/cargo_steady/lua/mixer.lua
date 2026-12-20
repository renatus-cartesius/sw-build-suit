-- Cargo Copter mixer and fast tilt loop.
-- The motors run at full throttle while flying: an electric motor holds its shaft near 20 rps
-- whatever the load, so each propeller's thrust is set by its collective alone. In the game a
-- propeller's thrust is about full * p^2 * (rps / 19.8)^3 with p the effective pitch (blade
-- pitch 0 + collective), so the mixer turns each propeller's thrust share into
-- p = sqrt(share) / (rps / 19.8)^1.5.
local FX = { -1, 1, -1, 1 }        -- left -, right +
local FZ = { 1, 1, -1, -1 }        -- front +, rear -
local SIDE = { 1, -1, 1, -1 }      -- servo sign: right servos face the other way
local TAU, DT = 6.2832, 1 / 60

local function clamp(x, a, b) return math.max(a, math.min(b, x)) end
local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end

local iA, iB = 0, 0
function onTick()
  local g = input.getNumber
  local landed = input.getBool(1)
  -- Flying: not landed and asked for lift (in the first ticks the landed flag is not set yet).
  local on = not landed and input.getNumber(1) > 0
  local s, mv = clamp(P("Vector share", 0.5), 0, 0.9), P("Max vector", 0.4)
  local f, vc, yv, cA, cB = 0, 0, 0, 0, 0
  if on then
    f = g(1)
    vc = s * g(2)
    yv = g(4) * P("Yaw vector", 0.5)
    local kp, kd, ki = P("Tilt P", 0.6), P("Tilt D", 0.4), P("Tilt I", 0.1) * DT
    -- Nose down (a > 0) wants more front thrust; right side up (b > 0) more left thrust.
    local eA, eB = g(5) - (1 - s) * g(2), g(6) - g(3)
    iA, iB = clamp(iA + eA * ki, -0.1, 0.1), clamp(iB + eB * ki, -0.1, 0.1)
    cA = kp * eA + kd * g(7) + iA
    cB = kp * eB + kd * g(8) + iB
  else
    iA, iB = 0, 0
  end
  local full = P("Full rps", 19.8)
  for i = 1, 4 do
    local share = f + cA * FZ[i] - cB * FX[i]
    local rps = math.max(g(12 + i), 0.5 * full)
    local p = math.sqrt(clamp(share, 0, 1)) / (rps / full) ^ 1.5
    output.setNumber(i, on and 1 or 0)
    output.setNumber(i == 1 and 9 or i + 10, on and clamp(p, 0, 1) or 0)
  end
  local vl, vr = clamp(vc + yv, -mv, mv), clamp(vc - yv, -mv, mv)
  local sg, kv = P("Vector sign", 1) / TAU, P("Vector gain", 10)
  for i, d in ipairs({ vl, vr, vl, vr }) do
    local t = on and d * SIDE[i] * sg or 0
    output.setNumber(4 + i, clamp(kv * ((t - g(8 + i) + 0.5) % 1 - 0.5), -1, 1))
  end
  output.setNumber(10, on and vl or 0)
  output.setNumber(11, on and vr or 0)
  output.setBool(1, false)
end
