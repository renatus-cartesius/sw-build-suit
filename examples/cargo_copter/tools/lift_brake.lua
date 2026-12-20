-- Replay the lift request and shaft measurements from build 75 with level attitude.
local n, out = {}, {}
input = {getNumber = function(i) return n[i] or 0 end, getBool = function() return false end}
output = {setNumber = function(i,v) out[i] = v end, setBool = function() end}
property = {getNumber = function() return 0 end}
dofile(arg[1])
for _, row in ipairs({
  {0.1043,20.4956,18.6684,21.0468,22.0861},
  {0.0800,20.5473,17.1839,20.9780,22.9188},
  {0.0800,20.1186,16.2196,20.5490,23.0277},
  {0.0800,19.6635,15.5512,19.9740,22.2863}
}) do
  n[1] = row[1]
  for i=1,4 do n[12+i] = row[i+1] end
  for tick=1,6 do
    onTick()
    for i=1,4 do assert(out[i] == 0, "overspeed on shaft "..i) end
  end
end
n[1] = 0.436
for i=1,4 do n[12+i] = 15 end
onTick()
for i=1,4 do assert(out[i] > 0, "failed to restore power") end

-- At equal attitude, faster rotors must unload. A roll correction should
-- change the blade angles without kicking the motors into a speed oscillation.
for _, cargo in ipairs({false,true}) do
  input.getBool = function(i) return i==3 and cargo end
  dofile(arg[1])
  n[1] = cargo and 0.59 or 0.46
  n[13],n[14],n[15],n[16] = 19.4,17.4,19.4,17.4
  n[6] = 0
  onTick()
  assert(out[9]<out[12] and out[13]<out[14])
  local left,right,t = out[9],out[12],out[1]
  n[6] = 0.1
  onTick()
  assert(out[9]>left and out[12]<right and out[1]==t)
end
