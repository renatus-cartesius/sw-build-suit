-- Bizjet flight logger: `swb telemetry` on the game PC writes flight_log_bizjet.csv.
local COLS = 'tick,x,y,z,roll,yaw,pitch,vx,vy,vz,wroll,wyaw,wpitch,elevator,aileron,rudder,throttle,rps,speed'
local n, busy, wait, first = 0, false, 0, true
function onTick()
  n = n + 1
  if wait > 0 then wait = wait - 1 end
  if n % 6 ~= 0 or (busy and wait > 0) then return end
  local t = { n }
  for _, c in ipairs({ 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 20, 21, 22, 23, 24, 25 }) do
    t[#t + 1] = string.format('%.4f', input.getNumber(c))
  end
  async.httpGet(8765, '/log_bizjet?' .. (first and 'c=' .. COLS .. '&' or '') .. 'd=' .. table.concat(t, ','))
  first = false
  busy, wait = true, 60
end
function httpReply() busy = false end
