  local cargo = input.getBool(3)
  local base = P("Blade pitch", 0.23) + 0.17
  local nominal = cargo and 18.5 or 15.0
  output.setBool(1, false)
  for i = 1,4 do
    local speed = g(12+i)
    local delta = cA*FZ[i] - cB*FX[i]
    local target = nominal + delta
    local drive = (cargo and 0.010 or 0.0083)*target + 0.15*(target-speed)
    if f<0.11 and speed>15 then drive=0 end
    local scale = hover/math.max(nominal*0.9, speed)
    local blade = base*(f+(cargo and 0.93 or 0.56)*delta)*scale*scale/0.42 - 0.17
    output.setNumber(i, on and f>0 and clamp(drive,0,1) or (test==i and 0.2 or 0))
    output.setNumber(i==1 and 9 or i+10, on and f>0 and clamp(blade,-0.1,0.6) or 0)
  end
