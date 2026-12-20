local tab=0
function onTick()
    local g=input.getNumber
    local power=g(23)
    fine=input.getBool(3)
    x,z,h=g(1),g(3),(-g(17)*360)%360
    local mark=input.getBool(1)
    if (not rx or mark and not down) and g(13)<1 and (x~=0 or z~=0) then
        rx,rz,rh=x,z,h
    end
    down=mark
    if rx then
        local a=math.rad(rh)
        dx,dz=x-rx,z-rz
        dist=math.sqrt(dx*dx+dz*dz)
        cross=dx*math.cos(a)-dz*math.sin(a)
        output.setNumber(1,dist)
        output.setNumber(2,rh)
        output.setNumber(3,cross)
    end
    -- Physics channels 15/16 are tilts in turns, 17 is west-positive.
    values={g(13)*3.6,g(2),g(8),(-g(17)*360)%360,g(15)*360,-g(16)*360,
        g(24)*60,g(25),g(26),100*g(27),power*100,g(29)*100}
    local page=input.getBool(2)
    if page and not held then tab=(tab+1)%3 end
    held=page
    detail=tab==1
    if detail then
        values={g(1),g(3),g(7),g(9),g(11)*360,g(14)*360,
            g(18)*100,g(19)*100,g(20)*100,g(22)*100,power==0 and 1 or 0,g(28)}
    end
    state=input.getBool(4) and "PARK" or power==0 and "OFF" or g(24)<2.5 and "START" or "RUN"
end

-- 96 x 64 monitor. Five digits and a three-character label per column.
local labels={"KMH","ALT","V/S","HDG","PIT","BNK","RPM","C","LTR","BAT","THR","PRP"}
local extra={"X","Z","VX","VZ","YAW","ROT","AIL","ELV","RUD","PED","BRK","RAD"}
function onDraw()
    if not values then return end
    local s=screen
    if tab==2 then landing(s) return end
    s.setColor(6,15,24)
    s.drawClear()
    s.setColor(57,208,210)
    s.drawText(2,2,detail and "NAV/CTRL" or fine and "FINE" or "SKYLARK")
    s.setColor(255,199,76)
    s.drawText(68,2,state)
    for i,v in ipairs(values) do
        local x,y=i<=6 and 1 or 49,11+(i-1)%6*9
        s.setColor(120,176,203)
        s.drawText(x,y,detail and extra[i] or labels[i])
        if not detail and (i==8 and v>90 or i==9 and v<10 or i==10 and v<20) then
            s.setColor(255,96,60)
        else
            s.setColor(237,246,255)
        end
        local n=tostring(math.floor(v+0.5))
        if #n>5 then n="#####" end
        s.drawText(x+44-#n*5,y,n)
    end
end

-- North up. The amber line extends the saved runway in both directions.
function landing(s)
    local color,line,text=s.setColor,s.drawLine,s.drawText
    if not rx then
        color(8,20,30)
        s.drawClear()
        color(255,200,70)
        text(5,22,"STOP ON RUNWAY")
        text(5,34,"4 TO MARK")
        return
    end
    local mx,mz=(x+rx)/2,(z+rz)/2
    local zoom=math.min(50,math.max(0.25,dist/365))
    s.drawMap(mx,mz,zoom)
    local function pos(a,b)
        return map.mapToScreen(mx,mz,zoom,96,64,a,b)
    end
    local u,v=pos(rx,rz)
    local p,q=pos(x,z)
    local function vector(deg)
        return math.sin(math.rad(deg)),-math.cos(math.rad(deg))
    end
    local a,b=vector(rh)
    color(255,167,36)
    line(u-110*a,v-110*b,u+110*a,v+110*b)
    s.drawCircle(u,v,3)
    a,b=vector(h)
    color(5,25,40)
    s.drawTriangleF(p+6*a,q+6*b,p-4*a-4*b,q-4*b+4*a,p-4*a+4*b,q-4*b-4*a)
    color(0,242,255)
    s.drawTriangleF(p+5*a,q+5*b,p-3*a-3*b,q-3*b+3*a,p-3*a+3*b,q-3*b-3*a)
    color(5,18,28)
    s.drawRectF(0,0,96,9)
    s.drawRectF(0,55,96,9)
    local function deg(n) return string.format("%03d",math.floor(n+0.5)%360) end
    color(255,185,69)
    text(1,2,"RW "..deg(rh).."/"..deg(rh+180))
    color(0,242,255)
    text(61,2,"HDG "..deg(h))
    color(255,255,255)
    text(1,57,string.format("%.1fKM",dist/1000))
    text(43,57,string.format("XTK %+dM",math.floor(cross+0.5)))
end
