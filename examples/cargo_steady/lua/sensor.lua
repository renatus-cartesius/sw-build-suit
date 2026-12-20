-- Cargo Copter sensor conditioning; README.md. Outputs the BODY pitch and roll. The game's physics sensor sometimes drops out
-- (height 0, roll and pitch at +-pi, rates still right), seen in flight logs when the
-- electrics run low: roll and pitch are dead-reckoned from the rates meanwhile, the height from
-- the speeds.
local TAU, DT = 6.2832, 1 / 60
local ea, eb, h, bad, pa, pb, wa, wb = nil, nil, 0, 0, nil, nil, 0, 0
local ys = {}

function onTick()
  local g = input.getNumber
  -- Direct local tilt and compass channels avoid the Euler angles' +-pi branch jumps. Tilt Z is
  -- nose-up positive and tilt X right-side-up positive, in turns; the controller uses the opposite
  -- pitch sign and radians. The fifth flight log hit an Euler branch at 85 degrees: the old linear
  -- conversion invented a -6.25 rad roll and rejected good angles just after takeoff.
  local y, hd = g(2), g(17) * TAU
  local am, bm = -g(15) * TAU, g(16) * TAU
  local vx, vyb, vz = g(7), g(8), g(9)
  -- Tilt rates from the tilt channels themselves: the game's rate channels 10 and 12 turn with
  -- the heading (tenth flight log). A jump (dropout) keeps the last rate.
  local wy = g(11) * TAU
  pa, pb = pa or am, pb or bm
  local da, db = (am - pa) / DT, (bm - pb) / DT
  if math.abs(da) < 8 and math.abs(db) < 8 then wa, wb = da, db end
  pa, pb = am, bm
  -- World vertical component of the sensor's up axis. Unlike tilt, this also detects an inverted
  -- vehicle on the ground (both direct tilt channels can read zero while it is upside down).
  local A, B = g(4), g(6)
  local up = math.cos(A) * math.cos(B) + math.sin(A) * math.sin(g(5)) * math.sin(B)
  if input.getBool(1) and up < 0 then am = math.pi end
  if ea == nil or input.getBool(1) then
    ea, eb, bad = am, bm, 0
    h = y
  else
    ea, eb = ea + wa * DT, eb + wb * DT
    if math.abs(am - ea) < 0.3 and math.abs(bm - eb) < 0.3 then
      ea, eb, bad = am, bm, 0
    else
      bad = bad + 1
    end
  end
  -- Body speeds to the world's vertical speed; the height follows it and is pulled to the
  -- sensor's while that reads sensibly.
  local v = vyb * up - vz * math.sin(ea) + vx * math.sin(eb)
  -- The sensor's speeds trail the motion by about 0.2 s; its height does not. While the height
  -- reads sensibly the vertical speed comes from its change over three ticks.
  table.insert(ys, 1, y)
  ys[5] = nil
  if y > 1 and ys[4] and ys[4] > 1 and math.abs(y - ys[4]) < 1 then v = (y - ys[4]) / (3 * DT) end
  h = h + v * DT
  if y > 1 then h = h + (y - h) * 0.05 end
  for i, x in ipairs({ ea, eb, hd, wa, wb, wy, h, v, vx, vz }) do output.setNumber(i, x) end
  output.setBool(1, bad < 30)
end
