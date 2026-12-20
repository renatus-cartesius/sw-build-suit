-- Feed the recorded 20 Hz mixer inputs to the 60 Hz script. Hold each for
-- three ticks; outputs between samples in the real game are unknown.
local function fields(line)
    local r = {}
    for value in line:gmatch("[^,]+") do r[#r+1] = tonumber(value) end
    return r
end
local file = assert(io.open(arg[1]))
local props = {}
for k,v in file:read("*a"):gmatch('property number "([^"]+)" = ([%d.%-]+)') do
    props[k] = tonumber(v)
end
file:close()
property = {getNumber=function(key) return props[key] end}
local row, out
input = {getNumber=function(i) return row[i+1] end,
         getBool=function(i) return i==1 and row[2]==0 end}
output = {setNumber=function(i,v) out[i]=v end, setBool=function() end}
dofile(arg[2])
io.read()
for line in io.lines() do
    row, out = fields(line), {}
    assert(#row==25)
    for tick=1,3 do onTick() end
    print(table.concat({row[1],out[1],out[9],out[2],out[12],out[3],out[13],out[4],out[14]},","))
end
