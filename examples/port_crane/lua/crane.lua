-- Port Crane controller. Drive mode: W/S throttle, A/D steer. Arm mode (hotkey 1, brakes on):
-- W/S reach, A/D slew, up/down arrows lift, left/right arrows turn the spreader.
-- Hotkey 2: magnets, hotkey 3: park the arm. Brakes hold while W/S is released. See README.
V=0.25
L1=14*V L2=16*V SY=8*V D=12.5*V
PI=math.pi TAU=2*PI
R=16*V H=9.5*V T=0 Y=0
arm=false mag=false park=false
pm=false pg=false pp=false
sv=0 pt=0 Q=0 I={0,0,0,0}

function prop(n, d)
	local x = property.getNumber(n)
	if x == nil or x == 0 then return d end
	return x
end

function clamp(x, a, b) return math.max(a, math.min(b, x)) end

-- Joint angles (rad, from the build pose) for the magnet face at reach r, height h:
-- boom from vertical, stick from square to the boom.
function ik(r, h)
	local dx, dy = r, h + D - SY
	local d = clamp(math.sqrt(dx * dx + dy * dy), L2 - L1 + 0.1, L1 + L2 - 0.05)
	local a = math.atan(dy, dx) + math.acos((L1 * L1 + d * d - L2 * L2) / (2 * L1 * d))
	local b = math.acos((L1 * L1 + L2 * L2 - d * d) / (2 * L1 * L2))
	return a - PI / 2, PI / 2 - (PI - b)
end

function onTick()
	local ad, ws, lr, ud = input.getNumber(1), input.getNumber(2), input.getNumber(3), input.getNumber(4)
	local km, kg, kp = input.getBool(1), input.getBool(2), input.getBool(3)
	if km and not pm then arm = not arm end
	if kg and not pg then mag = not mag end
	if kp and not pp then park = true pt = 30 end
	pt = math.max(pt - 1, 0)
	pm, pg, pp = km, kg, kp
	local dt = 1 / 60

	local thr, st = 0, 0
	if arm then
		if pt == 0 and math.max(math.abs(ad), math.abs(ws), math.abs(ud), math.abs(lr)) > 0.3 then park = false end
		R = R + ws * prop("Reach speed", 0.8) * dt
		H = H + ud * prop("Lift speed", 0.6) * dt
		T = T - ad * prop("Slew speed", 0.07) * dt
		Y = clamp(Y + lr * 0.1 * dt, -0.25, 0.25)
	else
		thr = clamp(ws, -1, 1) * prop("Max throttle", 1)
		st = clamp(ad, -1, 1)
	end
	if park then
		R = R + clamp(prop("Park reach", 3) - R, -0.5 * dt, 0.5 * dt)
		H = H + clamp(prop("Park height", 4) - H, -0.4 * dt, 0.4 * dt)
		T = T + clamp(math.floor(T + 0.5) - T, -0.07 * dt, 0.07 * dt)
		Y = Y + clamp(-Y, -0.07 * dt, 0.07 * dt)
	end
	R, H = clamp(R, 1.5, 7.2), clamp(H, -1.5, 7)
	local dy = H + D - SY
	local m = L1 + L2 - 0.1
	if R * R + dy * dy > m * m then R = math.sqrt(math.max(m * m - dy * dy, 2.25)) end

	local s, e = ik(R, H)
	-- Velocity pivots: PI position servos on their own Current Rotation (turns). In game
	-- shoulder - tilts the boom forward, elbow - lifts the stick.
	local g = prop("Joint gain", 16)
	local function sp(k, t, ch)
		local x = t - input.getNumber(ch)
		I[k] = clamp(I[k] + x * g * 0.25 * dt, -1, 1)
		return clamp(x * g + I[k], -1, 1)
	end
	local sh, el = input.getNumber(6), input.getNumber(7)
	local vs, ve, vy = sp(1, s / TAU, 6), sp(2, -e / TAU, 7), sp(4, -Y, 9)
	-- Wrist: level against the measured angles (they lag under a load).
	local vw = sp(3, el - sh, 8)

	-- Turret: P on the slew error, ramped; the set point leads the ring by at most 0.06 turns.
	local now = input.getNumber(5)
	local err = clamp(((T - now) + 0.5) % 1 - 0.5, -0.06, 0.06)
	T = now + err
	sv = sv + clamp(clamp(err * prop("Slew gain", 15), -1, 1) - sv, -dt, dt)
	-- Throttle: ramped up (wheelspin), down fast.
	local r = math.abs(thr) > math.abs(Q) and 0.5 or 2
	Q = Q + clamp(thr - Q, -r * dt, r * dt)

	output.setNumber(1, Q)
	output.setNumber(2, -st)
	output.setNumber(3, st)
	output.setNumber(4, sv)
	-- Pivots facing each other turn the other way.
	output.setNumber(5, vs)
	output.setNumber(6, -vs)
	output.setNumber(7, ve)
	output.setNumber(8, -ve)
	output.setNumber(9, vw)
	output.setNumber(10, vy)
	output.setNumber(11, R)
	output.setNumber(12, H)
	output.setNumber(13, T)
	output.setBool(1, mag)
	output.setBool(2, arm or ws == 0)
	output.setBool(3, arm)
	output.setBool(4, input.getBool(4))
end
