-- Run from examples/dockhand with lua tools/check_walk.lua.
local numbers, buttons, result = {}, {}, {}
input = {
    getNumber=function(k) return numbers[k] or 0 end,
    getBool=function(k) return buttons[k] or false end
}
output = {
    setNumber=function(k,x) result[k]=x end,
    setBool=function() end
}
dofile("lua/loader.lua")
local function check(l,r)
    onTick()
    assert(math.abs(result[2]-l)<1e-6 and math.abs(result[3]-r)<1e-6)
end
numbers[14]=0.499
check(0,0)
numbers[2]=1
numbers[14]=-0.499
for i=1,100 do check(1,1) end
numbers[14]=-0.40
for i=1,100 do onTick() end
assert(result[2]>result[3])
numbers[1]=-1
check(0.15,1)
numbers[1]=0
check(1,1)
buttons[2]=true
check(0,0)
buttons[3],buttons[4],buttons[5]=true,true,true
check(0.7,0.7)
buttons[6]=true
check(0,0)

dofile("lua/gait.lua")
-- Capture angular targets before the joint servos apply speed limits.
function servo(k,x) result[k]=x end
for _,direction in ipairs({1,-1}) do
    numbers[1],numbers[2]=0,0
    onTick()
    for i=1,6 do assert(result[i]==0) end
    numbers[1],numbers[2]=direction,direction
    local cycle=direction==1 and 60 or 112
    for t=1,cycle do
        onTick()
        for j=3,6,3 do
            assert(math.abs(result[j-2]+result[j-1]-result[j])<1e-7)
        end
        if t==cycle/4 then assert(result[5]<0 and result[2]<=0) end
        if t==cycle*3/4 then assert(result[2]>0 and result[5]>=0) end
    end
end
print("Heading wrap, steering, grip interlock, planting and both gait cycles passed")

-- Both support intervals must overlap and each leg must swing independently.
local shared=0
for tick=0,999 do
    local t=tick/1000
    local _,left=step(t)
    local _,right=step((t+0.5)%1)
    assert(left==0 or right==0)
    if left==0 and right==0 then shared=shared+1 end
end
assert(math.abs(shared-80)<=2)
print("Shared support intervals passed")

-- The suspended cab must oppose tilt independently of any walking input.
numbers,buttons,result={},{},{}
cp,cr,bp,br=nil,nil,nil,nil
numbers[11],numbers[12]=0.01,-0.01
onTick()
assert(result[7]<0 and result[15]==-result[7] and result[8]>0)
numbers[11],numbers[12]=0,0
onTick()
onTick()
assert(result[7]==0 and result[8]==0 and result[15]==0)
-- Travel period with a full grip and the two opposed turn commands.
for _,case in ipairs({{0.7,0.7,true,80},{0.85,-0.85,false,108},{-0.85,0.85,false,80}}) do
    numbers[1],numbers[2],buttons[1]=case[1],case[2],case[3]
    phase=0
    for tick=1,case[4] do onTick() end
    assert(math.min(phase,1-phase)<1e-6)
end
print("Cab leveling, loaded cycle and pivot timing passed")
