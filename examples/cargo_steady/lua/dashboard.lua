-- 96 x 64. Generator output is the game's native Output signal.
local v,b={},{}
local speed,low=0,0
function onTick()
    for i=1,13 do v[i]=input.getNumber(i) end
    v[1],v[2],v[3]=v[7],v[8],v[9]
    v[7],v[8],v[9]=input.getNumber(14),input.getNumber(15),input.getNumber(16)
    for i=1,4 do b[i]=input.getBool(i) end
    local horizontal=math.sqrt(math.max(0,v[1]^2+v[2]^2+v[3]^2-v[13]^2))
    speed=speed+(horizontal*3.6-speed)*0.18
    low=math.min(v[6],v[7],v[8],v[9])
    output.setNumber(1,low*100)
    output.setBool(1,true)
end

local ink={227,241,248}
local dim={136,170,194}
local cyan={56,220,236}
local green={101,231,154}
local amber={255,190,66}
local red={255,79,63}
local function color(c) screen.setColor(c[1],c[2],c[3]) end
local function txt(x,y,c,s)
    color(c)
    screen.drawText(x,y,s)
end
local function box(x,y,w,h,c)
    color(c)
    screen.drawRectF(x,y,w,h)
end
local function pct(q)
    return math.min(100,math.max(0,math.floor(q*100+.5)))
end
local fmt=string.format
function onDraw()
    if not v[1] then return end
    box(0,0,96,64,{5,13,22})
    box(0,0,96,9,{17,44,59})
    local status=b[3] and "GND" or (b[2] and "LOAD" or "AIR")
    if low<.35 then status="LOW" end
    if not b[4] then status="IMU" end
    txt(2,2,(low<.35 or not b[4]) and red or green,status)
    txt(32,2,dim,"HDG")
    txt(51,2,ink,fmt("%03d",math.floor(v[5]*360+.5)%360))
    txt(72,2,b[1] and green or dim,b[1] and "RUN" or "OFF")
    txt(2,12,cyan,"KMH")
    txt(26,12,cyan,"ALT M")
    txt(64,12,cyan,"V M/S")
    txt(2,20,ink,fmt("%3.0f",math.min(speed,999)))
    txt(26,20,ink,fmt("%5.0f",v[4]))
    txt(63,20,ink,fmt("%+5.1f",math.min(99.9,math.max(-99.9,v[13]))))
    box(2,28,92,1,{34,58,77})
    for i,name in ipairs({"LF%","RF%","LR%","RR%"}) do
        local x=2+(i-1)*24
        local q=pct(v[i+5])
        local c=v[i+5]<.35 and red or (q<50 and amber or green)
        txt(x,31,dim,name)
        box(x,38,19,3,{37,56,71})
        if q>0 then box(x,38,math.max(1,math.floor(q*.19+.5)),3,c) end
        txt(x,43,c,fmt("%3d",q))
    end
    txt(2,51,dim,"GEN")
    txt(22,51,ink,fmt("%4.0f",math.min(9999,v[11])))
    txt(51,51,dim,"AUX")
    txt(71,51,ink,fmt("%3d%%",pct(v[10])))
    txt(2,58,dim,"DIESEL")
    txt(42,58,ink,fmt("%4.1f RPS",math.min(99.9,v[12])))
end
