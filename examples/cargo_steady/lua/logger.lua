-- Cargo Copter flight logger: `swb telemetry` on the game PC writes flight_log_cargo.csv.
local COLS = 'tick,y,ws,yaw,lr,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,charge_lf,ud,charge_rf,charge_lr,charge_rr,rps_lf,rps_rf,rps_lr,rps_rr,valid,landed,avg_rps,paired,min_charge,low,mag_lf,mag_rf,mag_lr,mag_rr,motor_lf,boost'
local n, busy, wait, first = 0, false, 0, true
function onTick()
  n = n + 1
  local g = input.getNumber
  local q = math.min(g(30), g(3), g(31), g(32))
  local low = n > 120 and not input.getBool(2) and q < 0.35
  output.setBool(1, low and n % 300 < 20)
  if wait > 0 then wait = wait - 1 end
  if n % 3 ~= 0 or (busy and wait > 0) then return end
  local t = { n }
  for _, c in ipairs({ 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16, 17, 20, 21, 22, 23, 24, 25, 26, 27, 30, 1, 3, 31, 32, 13, 14, 18, 19 }) do
    t[#t + 1] = string.format('%.4f', input.getNumber(c))
  end
  t[1] = n
  t[#t + 1] = input.getBool(1) and 1 or 0
  t[#t + 1] = input.getBool(2) and 1 or 0
  t[#t + 1] = (input.getNumber(13)+input.getNumber(14)+input.getNumber(18)+input.getNumber(19))/4
  t[#t+1] = input.getBool(3) and 1 or 0
  t[#t+1] = q
  t[#t+1] = low and 1 or 0
  for i=4,7 do t[#t+1] = input.getBool(i) and 1 or 0 end
  t[#t+1] = input.getNumber(28)
  t[#t+1] = input.getBool(8) and 1 or 0
  async.httpGet(8765, '/log_cargo?' .. (first and 'c=' .. COLS .. '&' or '') .. 'd=' .. table.concat(t, ','))
  first = false
  busy, wait = true, 60
end
function httpReply() busy = false end
