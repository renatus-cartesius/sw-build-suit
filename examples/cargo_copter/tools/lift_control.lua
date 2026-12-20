  -- Hold shaft speed separately from the attitude loop. Compensate for
  -- measured speed squared while retaining collective authority in a gust.
  local cargo = input.getBool(3)
  local target = hover + (cargo and 4.4 or 1.1)
  local base = P("Blade pitch", 0.23) + 0.17
  output.setBool(1, false)
  for i = 1,4 do
    local speed = g(12+i)
    local drive = (cargo and 0.0066 or 0.0055)*target + 0.08*(target-speed)
    if f < 0.15 and speed > 12 then drive = 0 end
    local delta = 1.1*(cA*FZ[i] - cB*FX[i])
    local scale = hover / math.max(target*0.9, speed)
    local blade = base*(f+delta)*scale*scale/0.42 - 0.17
    output.setNumber(i, on and f>0 and clamp(drive,0,1) or (test==i and 0.2 or 0))
    output.setNumber(i==1 and 9 or i+10, on and f>0 and clamp(blade,-0.12,0.65) or 0)
  end
