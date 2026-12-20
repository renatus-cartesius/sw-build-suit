phase=0
function servo(i,x)
    output.setNumber(i,math.max(-1,math.min(1,gain*(x-input.getNumber(i+2)))))
end

function onTick()
    local n=input.getNumber
    local amount=math.max(math.abs(n(1)),math.abs(n(2)))
    -- Ease off the joint drives after the feet return to neutral.
    if amount>0.02 then settling=1 elseif settling then settling=settling+1 end
    gain=settling and settling>60 and 52 or 60
    local reverse=n(1)+n(2)<-0.01
    local period=reverse and 180 or 104
    if amount>0.02 then phase=(phase+1/period)%1 else phase=0 end
    for i=1,2 do
        local sign=i==1 and -1 or 1
        local p=phase*math.pi*2+(i-1)*math.pi
        local swing=n(i)*(reverse and 0.018 or 0.031)*math.cos(p)
        local lift=(reverse and 0.013 or 0.014)*math.max(0,-math.sin(p))*amount
        if not reverse then
            -- Extend the stance leg near heel strike and toe-off.
            lift=lift-2.0*swing*swing
        end
        local j=i*3
        servo(j-2,sign*(swing+lift))
        servo(j-1,-sign*2*lift)
        -- Cancel thigh and shin rotation to keep the boot level.
        servo(j,sign*(swing-lift))
    end
end
