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
    local cycle=direction==1 and 104 or 180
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
