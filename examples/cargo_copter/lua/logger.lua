-- Cargo Copter flight logger: `swb telemetry` on the game PC writes flight_log_cargo.csv.
local COLS = 'tick,y,roll,yaw,pitch,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr,valid'
local n, busy, wait, first = 0, false, 0, true
function onTick()
  n = n + 1
  if wait > 0 then wait = wait - 1 end
  if n % 6 ~= 0 or (busy and wait > 0) then return end
  local t = { n }
  for _, c in ipairs({ 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16, 17, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 1, 3, 31, 32 }) do
    t[#t + 1] = string.format('%.4f', input.getNumber(c))
  end
  t[1] = n
  t[#t + 1] = input.getBool(1) and 1 or 0
  async.httpGet(8765, '/log_cargo?' .. (first and 'c=' .. COLS .. '&' or '') .. 'd=' .. table.concat(t, ','))
  first = false
  busy, wait = true, 60
end
function httpReply() busy = false end
