-- Hip, knee and ankle targets in turns. One timer drives both leg groups.
phase=0
function servo(i,x)
    output.setNumber(i,math.max(-1,math.min(1,gain*(x-input.getNumber(i+2)))))
end

-- Travel under load, then bend the knee and bring the foot through.
-- The two groups overlap in stance for 8% of each cycle.
function step(t)
    if t<0.54 then
        local u=t/0.54
        return 1-2*u,0
    end
    local u=(t-0.54)/0.46
    return -math.cos(math.pi*u),math.sin(math.pi*u)
end

function onTick()
    local n=input.getNumber
    local amount=math.max(math.abs(n(1)),math.abs(n(2)))
    local out=output.setNumber
    for k=9,12 do out(k+2,n(k)) end
    -- Dampen the suspended cab using its angular rate and chassis motion.
    local function stabilize(cab,body,pc,pb,feed,k,d)
        local rate=(cab-(pc or cab))*60
        local baseRate=(body-(pb or body))*60
        return math.max(-1,math.min(1,-k*cab-d*rate-feed*baseRate))
    end
    local x=stabilize(n(11),n(9),cp,bp,5,20,4)
    out(7,x)
    out(15,-x)
    local roll=stabilize(n(12),n(10),cr,br,1,10,1)
    if n(1)*n(2)>0 then roll=roll+22*n(10) end
    out(8,math.max(-1,math.min(1,roll)))
    cp,cr,bp,br=n(11),n(12),n(9),n(10)
    if amount>0.02 then settling=1 elseif settling then settling=settling+1 end
    local load=input.getBool(1)
    gain=load and 25 or settling and settling>60 and 52 or 60
    local reverse=n(1)+n(2)<-0.01
    local pivot=n(1)*n(2)<0
    local period=reverse and 112 or pivot and (n(1)<0 and 80 or 108) or load and 80 or 60
    ramp=amount>0.02 and math.min(1,(ramp or 0)+1/90) or 0
    if amount>0.02 then phase=(phase+1/period)%1 else phase=0 end
    for i=1,2 do
        local sign=i==1 and -1 or 1
        local t=(phase+(pivot and n(1)<0 and 0.5 or 0)+(i-1)*0.5)%1
        local travel,clearance=step(t)
        -- Blend the timed transfer with a rounded sweep to soften touchdown.
        travel=0.55*travel+0.45*math.cos(2*math.pi*t)
        local swing=n(i)*(reverse and 0.019 or pivot and (n(1)<0 and 0.025 or 0.032) or 0.031)*travel*ramp
        local lift=(reverse and 0.013 or pivot and 0.024 or 0.014)*clearance*amount*ramp
        if not reverse then lift=lift-2*swing*swing end
        local j=i*3
        servo(j-2,sign*(swing+lift))
        servo(j-1,-sign*2*lift)
        servo(j,sign*(swing-lift))
    end
end
