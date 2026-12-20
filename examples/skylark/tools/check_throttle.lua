-- Hold a partial command, trim it by five points, then exercise the cutout.
local axis,keys,signals=0,{},{}
input={getNumber=function(i) return i==23 and axis or i==24 and 20 or 0 end,
       getBool=function(i) return keys[i] or false end}
output={setNumber=function(i,v) signals[i]=v end,setBool=function() end}
dofile("lua/flight.lua")
local function run(ticks,command,expected)
    axis=command
    for i=1,ticks do onTick() end
    for _,i in ipairs({5,6,12}) do assert(math.abs(signals[i]-expected)<0.0001) end
end
run(120,1,0.5)
run(300,0,0.5)
keys[3]=true
run(60,-1,0.45)
keys[3]=false
run(300,0,0.45)
keys[1]=true
run(1,1,0)
