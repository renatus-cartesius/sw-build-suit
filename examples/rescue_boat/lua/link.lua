-- Sea Chart link: routes from the Sea Chart addon when it answers, else the built-in planner's.
-- In: the planner's frame (routes at 3 and 16, GPS and goal at 29-32), 1 keypad "SC value",
-- 15 the running route (Voyage's choice), bool 1 active.
-- Out: the same frame for Voyage; 1 the request number for the dial "SC request", 2 is 1
-- while the routes come from the addon.
-- Stream from the addon: tools/sea_chart_link.lua.
N,S,B=input.getNumber,output.setNumber,input.getBool
req,buf,tick,alive,asked=0,{},0,-1e9,-1e9
function D(a,b,c,d) return ((c-a)^2+(d-b)^2)^.5 end
function onTick()
    tick=tick+1
    local x,y,X,Y,on=N(29),N(30),N(31),N(32),B(1)
    if on and (not was or X~=gx or Y~=gy) then req,buf,R,asked=req+1,{},nil,tick end
    was,gx,gy=on,X,Y
    if not on then R=nil end
    -- The keypad alternates a marker (-1e7 - index; -1e7 alone while the addon plans) and a number.
    local v=N(1)
    if v<-9999999.5 then
        alive=tick
        local i=math.floor(-10000000-v+.5)
        cur=i>0 and i or nil
    elseif cur then buf[cur]=v end
    -- A complete answer for this goal: counts at 2 and 3, the goal at 6 and 7, waypoints from 8.
    if on and not R and buf[2] and buf[3] and buf[6] and buf[7] and math.abs(buf[6]-X)<1 and math.abs(buf[7]-Y)<1 then
        local k,ok=8,buf[4] and buf[5]
        for c=8,7+2*(buf[2]+buf[3]) do ok=ok and buf[c]~=nil end
        if ok then
            R={}
            for j=1,2 do
                local r={}
                for _=1,buf[j+1] do r[#r+1]={buf[k],buf[k+1]} k=k+2 end
                R[j]=r
            end
        end
    end
    -- The addon answers within a second of a request (it shows index -1 while planning).
    local addon=R or on and(tick-alive<600 or tick-asked<60)
    S(1,req)
    S(2,addon and 1 or 0)
    if not addon then
        for c=3,32 do S(c,N(c)) end
        return
    end
    local r=R and R[N(15)]
    if r and #r>1 and D(x,y,r[1][1],r[1][2])<40 then table.remove(r,1) end
    for j=1,2 do
        local r,n,m,u,w=R and R[j] or {},13*j-10,0,x,y
        for _,c in ipairs(r) do m=m+D(u,w,c[1],c[2]) u,w=c[1],c[2] end
        S(n,R and #r or j==1 and -1 or 0)
        S(n+1,m)
        for i=1,5 do
            local c=r[i] or {0,0}
            S(n+2*i,c[1]) S(n+2*i+1,c[2])
        end
    end
    for c=29,32 do S(c,N(c)) end
end
