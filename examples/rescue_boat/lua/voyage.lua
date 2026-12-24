-- Route frame (from Link): per route at 3 and 16 the waypoint count, the length from the boat,
-- then the next five waypoints as XY pairs.
-- Fuel channels replace the laser commands. GPS and goal occupy 29-32.
local N,B,S=input.getNumber,input.getBool,output.setNumber
local selected,run,prevCycle,prevGo=1,0,false,false
local gx,gy,oldX,oldY,speed
function onTick()
    local x,y,X,Y=N(29),N(30),N(31),N(32)
    local cycle,go,on,home=B(1),B(2),B(3),B(4)
    local changed=X~=gx or Y~=gy
    if not on or changed then selected,run=1,0 end
    gx,gy=X,Y
    if oldX then
        local v=((x-oldX)^2+(y-oldY)^2)^.5*60
        if v<30 then speed=speed+(v-speed)*.01 end
    else speed=0 end
    oldX,oldY=x,y
    local usable=2*math.min(N(1),N(2))-20
    local rate=math.max(1,property.getNumber("Litres per km"))
    local function option(j)
        local k=13*j-10
        local n,m=N(k),N(k+1)
        if n<1 then return end
        local turns=n-1
        local seconds=m/(run==j and speed>2 and speed or 12)+turns*5+6
        local fuel=(m+turns*60+72)*rate/1000
        if fuel*1.25>usable then return end
        return {k,n,m,seconds,fuel}
    end
    local routes={option(1),option(2)}
    local state=1
    if not on then state=0
    elseif changed or N(3)<0 then state=1
    elseif N(3)+N(16)==0 then state=2
    elseif not routes[1] and not routes[2] then state=3
    else
        if not routes[selected] then selected,run=3-selected,0
        elseif run==0 and cycle and not prevCycle and routes[3-selected] then
            selected=3-selected
        end
        if home or go and not prevGo and lastPreview==selected then run=selected end
        state=run>0 and 5 or 4
    end
    if state~=5 then run=0 end
    prevCycle,prevGo=cycle,go
    lastPreview=state==4 and selected or nil
    local r=state>=4 and routes[selected]
    S(1,run)
    S(2,state)
    local shown=r and math.min(r[2],5) or 0
    S(3,shown)
    for i=1,shown*2 do S(3+i,N(r[1]+1+i)) end
    S(16,selected)
    S(17,routes[3-selected] and 1 or 0)
    S(21,run>0 and N(r[1]+2) or 1e9)
    S(22,run>0 and N(r[1]+3) or 1e9)
    S(29,r and r[4] or 0)
    S(30,r and r[5] or 0)
    S(31,r and r[3] or 0)
end
