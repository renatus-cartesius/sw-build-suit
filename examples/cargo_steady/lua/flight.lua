-- Cargo Copter flight controller (no gyro); loops and channels: README.md.
local TAU, DT = 6.2832, 1 / 60
n, base, landed, mag, lk, H, Yt, iV, iA, iB, gnd, vyt, vy, acc, vzt, vxt, lost, ca, cb = 0, nil, true, false, false, nil, nil, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0

local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end
local function ramp(x, to, r) return x + clamp(to - x, -r, r) end
local function wrap(a) return (a + math.pi) % TAU - math.pi end

function onTick()
  local g = input.getNumber
  local A, B, ys = g(1), g(2), P("Yaw sign", -1)
  local Y, dY, y = g(3) * ys, g(6) * P("Yaw rate sign", 1), g(7)
  local vx, vz = g(9), g(10)
  local ad, ws, lr, ud = g(11), g(12), g(13), g(14)
  acc = acc + ((g(8) - vy) / DT * 0.5 - acc) * 0.1
  vy = vy + (g(8) - vy) * 0.5
  lost = input.getBool(3) and 0 or lost + 1
  if lost > 300 then ws, lr, ud = 0, 0, -0.3 end
  local k = input.getBool(1)
  if k and not lk then mag = not mag end
  lk = k

  -- Height above the ground it last stood on (README.md: landing).
  n = n + 1
  if landed or n < 30 then base = y end
  local agl = y - base
  if landed then
    boost = input.getBool(2)
    iV, iA, iB, H, Yt, gnd, vyt, vzt, vxt, ca, cb = 0, 0, 0, nil, nil, 0, 0, 0, 0, 0, 0
    landed = ud <= 0.1 or math.abs(A) > 0.5 or math.abs(B) > 0.5
  end
  local f, cA, cB, u = 0, 0, 0, 0
  if not landed then
    local vc, w = P("Climb speed", 4)
    if math.abs(ud) > 0.05 then
      w, H = ud * vc, nil
      if w < 0 then w = math.max(w, -math.max(P("Touchdown speed", 0.7), 0.3 * (agl - 0.3))) end
    else
      H = H or y + vy * P("Stop lead", 1.5)
      w = clamp((H - y) * P("Height gain", 0.2), -vc, vc)
    end
    vyt = (math.abs(w) > math.abs(vyt) or w * vyt < 0) and ramp(vyt, w, 2 * DT) or w
    local ev = vyt - vy
    iV = clamp(iV + ev * P("Lift I", 0.002) * DT, -0.15, 0.15)
    local fh = P("Hover lift", 0.5) + (input.getBool(2) and P("Cargo lift", 0.2) or 0)
    f = fh + ev * P("Lift P", 0.05) - acc * P("Lift D", 0.04) + iV
    f = clamp(f / math.max(0.7, math.cos(A) * math.cos(B)), 0.08, 0.95)
    gnd = ud < -0.1 and (agl < 0.6 and gnd + 2 or f < fh - 0.1 and math.abs(vy) < 0.3 and gnd + 1 or 0) or 0
    landed = gnd > 120

    local kv, ki, am, ac = P("Speed gain", 0.015), P("Speed I", 0.003) * DT, P("Max tilt", 0.26), P("Accel", 1.5) * DT
    if boost then am,ki,kv = 0.16,ki*0.4,kv*0.65 end
    local z0, x0, dr = vzt, vxt, P("Drag tilt", 0.001)
    vzt = ramp(vzt, ws * (boost and 10 or P("Max speed", 15)), ac)
    vxt = ramp(vxt, lr * P("Side speed", 5), ac)
    iA = clamp(iA + (vzt - vz) * ki, -0.15, 0.15)
    iB = clamp(iB + (vx - vxt) * ki, -0.15, 0.15)
    local At = clamp((vzt - vz) * kv + iA + dr * vzt * math.abs(vzt) + (vzt - z0) * 6, -am, am)
    local Bt = clamp((vx - vxt) * kv + iB - dr * vxt * math.abs(vxt) - (vxt - x0) * 6, -am, am)

    cA, cB = ca + clamp(At - ca, -0.2 * DT, 0.2 * DT), cb + clamp(Bt - cb, -0.2 * DT, 0.2 * DT)
    ca, cb = cA, cB

    local tr, rt = P("Turn rate", 0.4)
    if math.abs(ad) > 0.05 then
      rt, Yt = ad * tr, nil
    else
      Yt = Yt or Y + dY * 1.2
      rt = clamp(wrap(Yt - Y) * P("Heading gain", 0.3), -tr, tr)
    end
    u = (rt - dY) * P("Yaw gain", 0.7)
  end

  for i, x in ipairs({ f, cA, cB, u, vy, Y / TAU }) do output.setNumber(i, x) end
  output.setBool(4, boost)
  output.setBool(1, mag)
  output.setBool(2, landed)
  output.setBool(3, input.getBool(2))
end
