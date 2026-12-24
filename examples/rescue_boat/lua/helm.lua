-- Helm: engines on/off, the twin-engine mix (captain or autopilot), trim and heel guards,
-- plus autopilot hazard cut from a radar/sonar safety controller. See README.md.
on, lastkey, guard, rud = false, false, 1, 0

local function prop(n, d)
    local v = property.getNumber(n)
    if v == nil or v ~= v or v == 0 then return d end
    return v
end
local function clamp(x, a, b) return math.max(a, math.min(b, x)) end

function onTick()
    local ws, ad, key = input.getNumber(1), input.getNumber(2), input.getBool(1)
    -- The autopilot steers while it is on (it hands back as soon as the captain steers).
    local ap = input.getBool(2)
    if ap then ws, ad = input.getNumber(4), input.getNumber(5) end
    local pitch = input.getNumber(3) * 360
    if key and not lastkey then on = not on end
    lastkey = key

    -- Hazard override (from radar/sonar safety controller).
    -- Autopilot only: 0 normal, positive < 1 reduce speed, >= 1 cut both drives.
    local haz = input.getNumber(7) or 0
    if ap and haz >= 1 then
        output.setNumber(1, 0) output.setNumber(2, 0)
        output.setNumber(3, guard) output.setBool(1, on) output.setNumber(4, rud)
        return
    end
    if ap and haz > 0 and ws > 0 then ws = ws * (1 - haz) end

    -- Trim guard: the bow rising above the limit cuts ahead power (it lifts and flies at speed).
    local lim = prop("Trim limit", 4)
    local g = clamp(1 - (pitch - lim) / 4, 0.2, 1)
    guard = g < guard and g or math.min(g, guard + 0.2 / 60)
    -- Heel guard: heeling over in a hard turn eases the helm and the power (it rolls over).
    local heel = math.abs(input.getNumber(6) * 360)
    local hg = clamp(1 - (heel - prop("Heel limit", 8)) / 10, 0.3, 1)
    if hg < guard then guard = hg end
    ad = ad * hg
    local k = prop("Steer share", 0.6)
    local l, r = ws + ad * k, ws - ad * k
    if l > 0 then l = l * guard end
    if r > 0 then r = r * guard end
    output.setNumber(1, clamp(l, -1, 1))
    output.setNumber(2, clamp(r, -1, 1))
    output.setNumber(3, guard)
    output.setBool(1, on)
    -- Rudders (hung upside down under the swim platform): a positive input turns the nose
    -- right, the same way as D. Reversed when going astern, where the wash runs the other way.
    -- They swing at "Rudder rate" (per second) up to "Rudder limit": the deep rudders' side
    -- force heels the shallow hull, most of all when they swing across.
    lim = prop("Rudder limit", 0.6)
    local want = clamp(ad * lim * prop("Rudder sign", 1) * (ws < -0.05 and -1 or 1), -lim, lim)
    local step = prop("Rudder rate", 0.6) / 60
    rud = rud + clamp(want - rud, -step, step)
    output.setNumber(4, rud)
end
