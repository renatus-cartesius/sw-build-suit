-- Run from examples/cargo_copter with lua tools/panel/test.lua.
local numbers = { [4]=121, [5]=-.25, [6]=.9, [7]=3, [8]=4, [9]=12,
    [10]=.83, [11]=240, [12]=12, [13]=4, [14]=.6, [15]=.34, [16]=.5 }
local flags = {true,false,false,true}
local text, dial, powered = {},0,false
input = {getNumber=function(i) return numbers[i] or 0 end, getBool=function(i) return flags[i] end}
output = {setNumber=function(_,n) dial=n end, setBool=function(_,b) powered=b end}
local function fits(x,y,w,h)
    assert(x>=0 and y>=0 and x+w<=96 and y+h<=64, "instrument outside screen")
end
screen = {setColor=function() end, drawRectF=fits, drawText=function(x,y,s)
    fits(x,y,#s*6,5)
    text[x..","..y] = s
end}
dofile((arg[0]:match("^(.*[/])") or "") .. "dashboard.lua")
for i=1,60 do onTick() end
onDraw()
assert(powered and dial==34)
assert(text["2,2"]=="LOW" and text["51,2"]=="270" and text["72,2"]=="RUN")
assert(tonumber(text["2,20"])==45 and tonumber(text["26,20"])==121)
assert(tonumber(text["63,20"])==4 and tonumber(text["22,51"])==240)
assert(text["71,51"]==" 83%" and text["42,58"]=="12.0 RPS")
for i,value in ipairs({90,60,34,50}) do
    assert(tonumber(text[(2+(i-1)*24)..",43"])==value)
end
numbers[15]=1
flags[2]=true
onTick()
onDraw()
assert(text["2,2"]=="LOAD" and dial==50)
flags[4]=false
onTick()
onDraw()
assert(text["2,2"]=="IMU")
