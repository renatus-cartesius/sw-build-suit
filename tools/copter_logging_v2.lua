-- QUADCOPTER ECU v2 + TELEMETRY (calmer altitude hold)
-- Out 1: x+ fan, 2: z+ fan, 3: x- fan, 4: z- fan
-- In: 1-14 physics sensor, 18 target alt, 19 alt, 20-23 gains
-- Sends a log row to http://localhost:8765/log_v2 every 6 ticks
local DT=1/60
local INV_PITCH,INV_ROLL=1.0,-1.0
local HOVER_THROTTLE=0.45
local ALT_SCALE,ATT_SCALE=0.5,0.5
local KP_ATT,KP_ALT=1.5,0.2
local THR_MIN,THR_MAX=0.15,0.85
local i_pitch,i_roll,i_alt=0,0,0
local PORT=8765
local tick,busy,wait=0,false,0

local function clamp(v,a,b) return math.max(a,math.min(b,v)) end

function onTick()
	local g=input.getNumber
	local kd_att,kd_alt,ki_att,ki_alt=g(20),g(21),g(22),g(23)
	local target_alt,alt=g(18),g(19)
	local vy=g(8)
	local roll,pitch=g(4),g(6)
	local gr,gp=g(10),g(12)

	local err_alt=target_alt-alt
	if ki_alt~=0 then i_alt=clamp(i_alt+err_alt*DT,-0.3,0.5) else i_alt=0 end
	local pid_alt=KP_ALT*err_alt+ki_alt*i_alt-kd_alt*vy
	local thr=clamp(HOVER_THROTTLE+ALT_SCALE*pid_alt,THR_MIN,THR_MAX)

	local ep=(0-pitch)*INV_PITCH
	if ki_att~=0 then i_pitch=clamp(i_pitch+ep*DT,-0.5,0.5) else i_pitch=0 end
	local pc=ATT_SCALE*(KP_ATT*ep+ki_att*i_pitch-kd_att*gp*INV_PITCH)

	local er=(0-roll)*INV_ROLL
	if ki_att~=0 then i_roll=clamp(i_roll+er*DT,-0.5,0.5) else i_roll=0 end
	local rc=ATT_SCALE*(KP_ATT*er+ki_att*i_roll-kd_att*gr*INV_ROLL)

	local m={clamp(thr+pc,0,1),clamp(thr+rc,0,1),clamp(thr-pc,0,1),clamp(thr-rc,0,1)}
	for k=1,4 do output.setNumber(k,m[k]) end

	tick=tick+1
	if wait~=0 then wait=wait-1 end
	if tick%6==0 and (wait==0 or not busy) then
		local t={tick,target_alt,alt,g(1),g(2),g(3),roll,g(5),pitch,g(7),vy,g(9),gr,g(11),gp,thr,pc,rc,m[1],m[2],m[3],m[4]}
		for k=1,#t do t[k]=string.format('%.4f',t[k]) end
		async.httpGet(PORT,'/log_v2?d='..table.concat(t,','))
		busy=true
		wait=60
	end
end

function httpReply(port,req,resp)
	busy=false
end
