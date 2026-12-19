-- Cargo Copter flight controller (no gyro); loops and channels: README.md.
local TAU, DT = 6.2832, 1 / 60
landed, mag, lk, H, Yt, iV, iA, iB, gnd, vyt, vy, acc, vzt, vxt, lost, ca, cb = true, false, false, nil, nil, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0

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
  -- Compass heading is left-positive, but the game's yaw-rate channel is right-positive.
  -- Their signs are independent: sharing Yaw sign here made a left spin command more left yaw.
  local Y, dY, y = g(3) * ys, g(6) * P("Yaw rate sign", 1), g(7)
  local vx, vz = g(9), g(10)
  local ad, ws, lr, ud = g(11), g(12), g(13), g(14)
  acc = acc + ((g(8) - vy) / DT * 0.5 - acc) * 0.1
  vy = vy + (g(8) - vy) * 0.5
  -- Sensor out for 5 s: stop following the pilot and come down gently.
  lost = input.getBool(3) and 0 or lost + 1
  if lost > 300 then ws, lr, ud = 0, 0, -0.3 end
  local k = input.getBool(1)
  if k and not lk then mag = not mag end
  lk = k

  if landed then
    iV, iA, iB, H, Yt, gnd, vyt, vzt, vxt, ca, cb = 0, 0, 0, nil, nil, 0, 0, 0, 0, 0, 0
    -- No takeoff when it lies tilted (upside down after a crash, or a bad sensor).
    landed = ud <= 0.1 or math.abs(A) > 0.5 or math.abs(B) > 0.5
  end
  local f, cA, cB, u = 0, 0, 0, 0
  if not landed then
    -- Arrows set a climb speed; released, hold where the climb stops.
    local vc, w = P("Climb speed", 4)
    if math.abs(ud) > 0.05 then
      w, H = ud * vc, nil
    else
      H = H or y + vy * P("Stop lead", 1.5)
      w = clamp((H - y) * P("Height gain", 0.3), -vc, vc)
    end
    -- Speeds up at 2 m/s/s.
    vyt = (math.abs(w) > math.abs(vyt) or w * vyt < 0) and ramp(vyt, w, 2 * DT) or w
    local ev = vyt - vy
    iV = clamp(iV + ev * P("Lift I", 0.002) * DT, -0.1, 0.3)
    f = P("Hover lift", 0.28) + (input.getBool(2) and P("Cargo lift", 0.12) or 0)
    f = f + ev * P("Lift P", 0.03) - acc * P("Lift D", 0.01) + iV
    f = clamp(f / math.max(0.7, math.cos(A) * math.cos(B)), 0.08, 0.8)
    -- Landed: told to sink, not sinking, 2 s.
    gnd = (ud < -0.1 and vyt < -1 and vy > -0.2) and gnd + 1 or 0
    landed = gnd > 120

    -- Speed set points ramp at "Accel". Tilt targets: accel and drag feedforward + PI.
    -- Nose down (A > 0) = forward, B < 0 = right.
    local kv, ki, am, ac = P("Speed gain", 0.015), P("Speed I", 0.003) * DT, P("Max tilt", 0.26), P("Accel", 1.5) * DT
    local z0, x0, dr = vzt, vxt, P("Drag tilt", 0.001)
    vzt = clamp(ramp(vzt, ws * P("Max speed", 15), ac), vz - 6, vz + 6)
    vxt = clamp(ramp(vxt, lr * P("Side speed", 5), ac), vx - 6, vx + 6)
    iA = clamp(iA + (vzt - vz) * ki, -0.15, 0.15)
    iB = clamp(iB + (vx - vxt) * ki, -0.15, 0.15)
    local At = clamp((vzt - vz) * kv + iA + dr * vzt * math.abs(vzt) + (vzt - z0) * 6, -am, am)
    local Bt = clamp((vx - vxt) * kv + iB - dr * vxt * math.abs(vxt) - (vxt - x0) * 6, -am, am)
    -- The tilt targets move at most 0.2 rad/s: a step (the acceleration feedforward makes one)
    -- would excite the fans' lag and dead time.
    cA, cB = ca + clamp(At - ca, -0.2 * DT, 0.2 * DT), cb + clamp(Bt - cb, -0.2 * DT, 0.2 * DT)
    ca, cb = cA, cB

    -- Turn keys: turn rate; released, hold heading.
    local tr, rt = P("Turn rate", 0.4)
    if math.abs(ad) > 0.05 then
      rt, Yt = ad * tr, nil
    else
      Yt = Yt or Y + dY * 1.6
      rt = clamp(wrap(Yt - Y) * P("Heading gain", 0.3), -tr, tr)
    end
    u = (rt - dY) * P("Yaw gain", 0.5)
  end

  -- To the mixer chip (which closes the fast tilt loop): lift share, tilt targets, yaw command.
  for i, x in ipairs({ f, cA, cB, u, vy, Y / TAU }) do output.setNumber(i, x) end
  output.setBool(1, mag)
  output.setBool(2, landed)
  output.setBool(3, input.getBool(2))
end
