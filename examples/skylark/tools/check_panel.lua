-- Run from examples/skylark using a local Lua interpreter.
local inputs = {[2]=120,[8]=-3,[13]=50,[17]=-0.25,[24]=15,[25]=72,[26]=137,[27]=0.94}
input = {getNumber=function(i) return inputs[i] or 0 end, getBool=function() return false end}
local function ignore() end
output = {setNumber=ignore,setBool=ignore}
local text = {}
screen = {setColor=ignore,drawClear=ignore,drawText=function(x,y,t)
    assert(x>=0 and x+5*#t<=96 and y>=0 and y+5<=64)
    text[#text+1]=t
end}
dofile("lua/panel.lua")
onTick()
onDraw()
assert(table.concat(text," ")=="SKYLARK OFF KMH 180 ALT 120 V/S -3 HDG 90 PIT 0 BNK 0 RPM 900 C 72 LTR 137 BAT 94 THR 0 PRP 0")
inputs[1],inputs[3],inputs[28]=15959,-3173,41
local function pressPage(i) return i==2 end
input.getBool=pressPage
text={}
onTick()
onTick()
onDraw()
assert(table.concat(text," ")=="NAV/CTRL OFF X 15959 Z -3173 VX 0 VZ 0 YAW 0 ROT 0 AIL 0 ELV 0 RUD 0 PED 0 BRK 1 RAD 41")

-- Mark east while stopped, then fly 400 m east and 100 m north.
local out,draws={},0
output.setNumber=function(i,v) out[i]=v end
screen.drawLine,screen.drawCircle,screen.drawTriangleF,screen.drawRectF=ignore,ignore,ignore,ignore
screen.drawMap=function() draws=draws+1 end
map={mapToScreen=function(cx,cz,zoom,w,h,x,z)
    return w/2+(x-cx)*w/(zoom*1000), h/2-(z-cz)*w/(zoom*1000)
end}
inputs[13]=0
input.getBool=function(i) return i==1 end
onTick()
assert(out[1]==0 and out[2]==90)
inputs[13],inputs[1],inputs[3],inputs[17]=50,16359,-3073,0
input.getBool=pressPage
text={}
onTick()
onDraw()
assert(draws==1 and math.abs(out[1]-math.sqrt(170000))<0.01)
assert(math.abs(out[3]+100)<0.01)
assert(table.concat(text," ")=="RW 090/270 HDG 000 0.4KM XTK -100M")
input.getBool=function(i) return i==1 end
onTick()
assert(out[2]==90) -- airborne mark ignored
input.getBool=pressPage
text={}
onTick()
onDraw()
assert(text[1]=="SKYLARK")
