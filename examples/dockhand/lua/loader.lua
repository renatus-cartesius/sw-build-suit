trim=0
height, grip = 0.055, false
function clamp(x,a,b) return math.max(a,math.min(b,x)) end
function onTick()
    local n,b,out = input.getNumber,input.getBool,output.setNumber
    local count = 0
    for i=1,4 do
        if b(i+1) then count=count+1 end
    end
    local ws = math.abs(n(2)) > 0.02 and n(2) or 0
    if b(1) and not prev and ws==0 and math.abs(n(12))<0.35 then grip=not grip end
    prev=b(1)
    height=clamp(height+n(3)*0.0007,-0.006,count==4 and 0.040 or 0.065)
    trim=clamp(trim+n(13)*0.00025,-0.06,0.06)
    for i=1,2 do
        local sign=i%2==1 and -1 or 1
        out(i+3,clamp((sign*height-n(i+3))*24,-1,1))
        out(i+8,clamp((-n(i+3)-n(i+7)+sign*trim)*30,-1,1))
    end
    if not start or (math.abs(n(1))<0.02 and ws==0) then start=n(14) end
    out(15,n(4))
    out(16,n(5))
    out(14,(start-n(14)+0.5)%1-0.5)
    local turn=n(1)*0.85
    -- Hold the last manually chosen heading while walking forward.
    if not course or ws<=0 or math.abs(turn)>0.02 or b(6) then
        course=n(14)
        errorAvg=0
    else
        local err=(n(14)-course+0.5)%1-0.5
        errorAvg=errorAvg+0.04*(err-errorAvg)
        local drift=errorAvg-clamp(errorAvg,-0.004,0.004)
        local yawRate=(err-errorAvg)*0.04*60
        if drift~=0 then turn=clamp(8*drift+3*yawRate,-0.42,0.42)*ws end
    end
    if b(6) or (count>0 and count<4) then ws,turn=0,0 end
    -- Shorter steps with cargo so the grippers travel less each stride.
    if count==4 then ws,turn=ws*0.70,turn*0.70 end
    out(2,clamp(ws+turn,-1,1))
    out(3,clamp(ws-turn,-1,1))
    output.setBool(3,count==4)
    out(8,count)
    out(13,trim)
    output.setBool(1,grip)
end
