power, lastPitch, lastBank = 0, 0, 0
function onTick()
    local g, put = input.getNumber, output.setNumber
    local fuel=g(26)+g(29)+g(30)
    local key = input.getBool(1)
    if key and not previous then parked = not parked end
    previous = key
    local stop = parked or false
    local mode=input.getBool(3)
    if mode and not lastMode then fine=not fine end
    lastMode=mode
    power = stop and 0 or math.max(0, math.min(1, power + g(23)/(fine and 1200 or 240)))
    local pitch, bank = g(15)*6.283, -g(16)*6.283
    -- Reject isolated sensor jumps and soften the stick near centre.
    local jump = math.abs(pitch-lastPitch)>0.25 or math.abs(bank-lastBank)>0.25
    if jump and not rejected then
        pitch,bank=lastPitch,lastBank
    end
    rejected = jump and not rejected
    local function stick(x) return x*(0.6+0.4*x*x) end
    local function limit(x) return math.max(-1,math.min(1,x)) end
    local gain = math.min(1,45/math.max(1,g(13)))
    local roll = limit(gain*(1.5*(bank-0.58*stick(g(20)))+7*(bank-lastBank)))
    put(1, roll)
    put(2, -roll)
    local elevator = limit(gain*(1.8*(pitch+0.04*math.min(1,g(13)/50)+0.58*stick(g(21)))+12*(pitch-lastPitch)))
    put(3,elevator)
    local rudder=limit(gain*(0.3*stick(g(22))-g(11)))
    put(4,rudder)
    put(12,power)
    put(5,power>0 and math.max(g(24)<4 and 0.4 or 0.18,power) or 0)
    local collective = power*math.max(0,math.min(1,(g(24)-4)/12))
    put(6,collective)
    put(8,g(24)*60)
    put(9,fuel) put(10,g(27))
    output.setBool(2,power>0 and g(24)<2.5)
    output.setBool(3,true)
    put(11,g(25))
    -- Capture runway heading while stopped. Release on pedal input or liftoff.
    if g(13)<1 then runway=g(17) end
    if g(13)>42 or math.abs(g(22))>0.05 then runway=nil end
    local correction=runway and limit(4*((g(17)-runway+0.5)%1-0.5)) or 0
    put(7,0.35*stick(g(22))/(1+g(13)/8)-correction)
    output.setBool(1, stop or power == 0)
    lastPitch, lastBank = pitch, bank
    output.setBool(4,fine or false)
    output.setBool(5,stop)
end
