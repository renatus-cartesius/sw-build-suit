-- Ground-only mixer. Key 4 starts a single pass or aborts it.
local tick, last = -1, false
function onTick()
  local key = input.getBool(2)
  if key and not last then tick = tick < 0 and 0 or -1 end
  last = key
  if not input.getBool(1) or math.abs(input.getNumber(5)) > 0.2
      or math.abs(input.getNumber(6)) > 0.2 then tick = -1 end

  -- Two seconds idle, then three seconds on and three off per station.
  local t = tick - 120
  local stage = math.floor(t / 360) + 1
  local active = t >= 0 and t % 360 < 180
  for i = 1, 4 do
    output.setNumber(i, active and (stage == i or stage == 5) and 0.3 or 0)
    local r = input.getNumber(8 + i)
    output.setNumber(4 + i, math.max(-1, math.min(1, 10 * ((0.5 - r) % 1 - 0.5))))
  end
  output.setNumber(9, active and 0.23 or 0)
  output.setNumber(10, 0)
  output.setNumber(11, 0)
  if tick >= 0 then tick = tick + 1 end
  if tick >= 1920 then tick = -1 end
end
