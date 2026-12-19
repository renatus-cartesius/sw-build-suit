-- Bizjet flight computer; README.md. Sensor: ch15 local Z tilt, ch16 local X tilt (turns);
-- ch10 / ch12 / ch11 angular rates (turns/s). Here pitch is nose up + and bank is right side down +.
local TAU, DT = 6.2832, 1 / 60
local function P(n, d)
  local v = property.getNumber(n)
  if v == nil or v ~= v or v == 0 then return d end
  return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

q, p, pa, pb = 0, 0, 0, 0
thr, state, timer, tgt, bk, parked, ek, bk_prev, pitch, bank, ie, ia = 0, 0, 0, 0, 0, true, false, false, nil, 0, 0, 0

function onTick()
  local g = input.getNumber
  local ad, ws, lr, ud = g(20), g(21), g(22), g(23)
  -- The sensor drops out at times (height 0, angles at +-pi, rates still right): follow the
  -- rates while the angles jump, and take the angles again when they agree.
  -- Direct local tilt channels avoid the Euler angles' +-pi branch jumps. Tilt Z is nose-up
  -- positive, tilt X right-side-up positive, in turns; this controller banks right-side-down +.
  local am, bm = g(15) * TAU, -g(16) * TAU
  if pitch == nil then pitch, bank, pa, pb = am, bm, am, bm end
  -- Rates from the tilt channels: the game's rate channels 10 and 12 turn with the heading.
  local da, db = (am - pa) / DT, (bm - pb) / DT
  if math.abs(da) < 8 and math.abs(db) < 8 then q, p = da, db end
  pa, pb = am, bm
  pitch, bank = pitch + q * DT, bank + p * DT
  if math.abs(am - pitch) < 0.3 and math.abs(bm - bank) < 0.3 then pitch, bank = am, bm end
  local yawr = g(11) * TAU  -- yaw rate is right-positive; compass heading is left-positive
  local rps, speed = g(24), g(25)

  -- Engine: key toggles; starting runs the start motor and the compressors until the engine
  -- turns by itself (or 25 s); the arrows set the throttle.
  local k = input.getBool(1)
  if k and not ek then state = state == 0 and 1 or 0; timer = 0 end
  ek = k
  local b = input.getBool(2)
  if b and not bk_prev then parked = not parked end
  bk_prev = b
  if state == 1 then
    timer = timer + DT
    if rps > P("Start RPS", 6) or timer > 25 then state = 2 end
  end
  thr = clamp(thr + ud * 0.3 * DT, 0, 1)
  local starting = state == 1
  local run = state >= 1
  -- Idle (0.15) once running: the chamber needs some throttle to keep burning.
  local throttle = run and (starting and 0.3 or 0.15 + 0.85 * thr) or 0

  -- Pitch attitude command (W pushes the nose down) and bank command (D rolls right).
  local mp, mb = P("Max pitch", 0.35), P("Max bank", 0.6)
  tgt = clamp(tgt - ws * 0.25 * DT, -mp, mp)
  tgt = clamp(tgt, pitch - 0.3, pitch + 0.3)
  local bt = ad * mb
  -- The integrals take up the trim (it changes with speed); off the ground only.
  local fly = speed > 25
  ie = fly and clamp(ie + (tgt - pitch) * P("Pitch I", 0.4) * DT, -0.5, 0.5) or 0
  ia = fly and clamp(ia + (bt - bank) * P("Bank I", 0.1) * DT, -0.3, 0.3) or 0
  local elev = P("Pitch P", 1.5) * (tgt - pitch) - P("Pitch D", 1.2) * q + ie
  local ail = P("Bank P", 1.2) * (bt - bank) - P("Bank D", 0.8) * p + ia
  -- Rudder: positive turns the nose left; the right arrow (lr > 0) asks for a right turn, and
  -- the damper pushes against the yaw rate (right turns positive).
  local rud = -lr * 0.5 + P("Yaw damper", 1) * yawr
  elev = clamp(elev, -1, 1) * P("Elevator sign", 1)
  ail = clamp(ail, -1, 1) * P("Aileron sign", 1)

  output.setNumber(1, ail)
  output.setNumber(2, -ail)
  output.setNumber(3, elev)
  output.setNumber(4, clamp(rud, -1, 1) * P("Rudder sign", 1))
  output.setNumber(5, throttle)
  output.setNumber(6, starting and 1 or 0)
  -- A wheel that is not mirrored turns left for +1.
  output.setNumber(7, -lr * P("Steer gain", 0.5))
  output.setNumber(8, pitch)
  output.setNumber(9, bank)
  output.setNumber(10, thr)
  output.setBool(1, starting)
  output.setBool(2, state == 2)
  output.setBool(3, parked or (not run and speed < 2))
end
