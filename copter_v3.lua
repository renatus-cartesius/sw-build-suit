-- QUADCOPTER ECU v3 + TELEMETRY
-- Altitude: height error gives a wanted climb speed, which sets the throttle
-- (an integral finds the hover throttle by itself). Attitude: PD on angles, gyro in rad/s.
-- Out 1: x+ fan, 2: z+ fan, 3: x- fan, 4: z- fan
-- In: 1-14 physics sensor, 18 target alt, 19 alt (20-23 not used any more)
-- Sends a log row to http://localhost:8765/log_v3 every 6 ticks
local DT=1/60
local TAU=2*math.pi
local INV_PITCH,INV_ROLL=1.0,-1.0
local HOVER=0.6
local KP_ALT,VUP,VDN=0.3,1.5,1.5
local KP_VY,KI_VY=0.25,0.02
local KP_ATT,KD_ATT,KI_ATT=1.2,3.0,0.0
local ATT_MAX=0.35
local THR_MIN,THR_MAX=0.2,1.0
local I_MIN,I_MAX=-0.3,0.3
local i_vy,i_pitch,i_roll=0,0,0
local PORT=8765
local tick,busy,wait=0,false,0

local function clamp(v,a,b) return math.max(a,math.min(b,v)) end
-- a less than b, written without the less-than sign (the vehicle file is XML)
local function lt(a,b) return a~=b and math.min(a,b)==a end

function onTick()
	local g=input.getNumber
	local target_alt,alt=g(18),g(19)
	local vy=g(8)
	local roll,pitch=g(4),g(6)
	local gr,gp=g(10)*TAU,g(12)*TAU

	-- altitude: outer loop gives a climb speed, inner loop holds it
	local vy_set=clamp(KP_ALT*(target_alt-alt),-VDN,VUP)
	local ev=vy_set-vy
	local thr=HOVER+KP_VY*ev+i_vy
	local thr_c=thr/math.max(0.7,math.cos(roll)*math.cos(pitch))
	if (lt(thr_c,THR_MAX) or lt(ev,0)) and (lt(THR_MIN,thr_c) or lt(0,ev)) then
		i_vy=clamp(i_vy+KI_VY*ev*DT,I_MIN,I_MAX)
	end
	thr=clamp(thr_c,THR_MIN,THR_MAX)

	-- attitude
	local ep=(0-pitch)*INV_PITCH
	i_pitch=clamp(i_pitch+ep*DT,-0.5,0.5)
	local pc=clamp(KP_ATT*ep+KI_ATT*i_pitch-KD_ATT*gp*INV_PITCH,-ATT_MAX,ATT_MAX)
	local er=(0-roll)*INV_ROLL
	i_roll=clamp(i_roll+er*DT,-0.5,0.5)
	local rc=clamp(KP_ATT*er+KI_ATT*i_roll-KD_ATT*gr*INV_ROLL,-ATT_MAX,ATT_MAX)

	local m={clamp(thr+pc,0,1),clamp(thr+rc,0,1),clamp(thr-pc,0,1),clamp(thr-rc,0,1)}
	for k=1,4 do output.setNumber(k,m[k]) end

	tick=tick+1
	if wait~=0 then wait=wait-1 end
	if tick%6==0 and (wait==0 or not busy) then
		local t={tick,target_alt,alt,g(1),g(2),g(3),roll,g(5),pitch,g(7),vy,g(9),g(10),g(11),g(12),thr,pc,rc,m[1],m[2],m[3],m[4]}
		for k=1,#t do t[k]=string.format('%.4f',t[k]) end
		async.httpGet(PORT,'/log_v3?d='..table.concat(t,','))
		busy=true
		wait=60
	end
end

function httpReply(port,req,resp)
	busy=false
end
