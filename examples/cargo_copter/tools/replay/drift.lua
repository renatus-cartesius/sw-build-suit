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
-- Replay the unloaded speed loops only. Reset between takeoff attempts.
local g, out = {}, {}
input = {getNumber=function(i) return g[i] or 0 end, getBool=function(i) return i==3 end}
output = {setNumber=function(i,v) out[i]=v end, setBool=function() end}
io.read()
local last
for line in io.lines() do
    local tick, ws, lr, vx, vz, ud, vy = table.unpack(fields(line))
    if not last or tick ~= last+3 then dofile(arg[2]) end
    last = tick
    g[12],g[13],g[9],g[10],g[14],g[8] = ws,lr,vx,vz,ud,vy
    for i=1,3 do onTick() end
    print(table.concat({tick,out[2],out[3]},","))
end
