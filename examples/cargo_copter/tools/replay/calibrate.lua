  -- One shot. The mixer runs four unloaded shaft pulses on the same hotkey.
  local k = input.getBool(1)
  if k and not lk then
    if seq then stop=true else seq=0 origin=y end
  end
  lk = k
  ad,ws,lr,ud = 0,0,0,0
  if seq then
    seq = seq+1
    if math.max(math.abs(A),math.abs(B))>0.35 or lost>30 or seq>1680 then stop=true end
    if seq>720 and seq<=840 and y<origin+3 then ud=0.55 end
    if seq>1140 or y>origin+5 then ud=-0.65 end
    if stop then ud=0 landed=true end
  end
