-- Telemetry screen (2x2 monitor): speed, heading, both engines, fuel, battery, autopilot.
-- Inputs and behaviour: mc/telemetry.swmc, README.md.
v, b, lx, ly, spd, fl, fr, bat, dist = {}, {}, nil, nil, 0, 0, 0, 0, 0

function onTick()
    for i = 1, 11 do v[i] = input.getNumber(i) end
    for i = 1, 4 do b[i] = input.getBool(i) end
    -- Speed over ground from the GPS (m per tick), smoothed, in knots.
    if lx then
        local d = math.sqrt((v[1] - lx) ^ 2 + (v[2] - ly) ^ 2) * 60
        if d < 40 then spd = spd + (d - spd) * 0.05 end
    end
    lx, ly = v[1], v[2]
    fl, fr, bat, dist = v[8], v[9], v[10], v[11]
end

local function row(n, label, text, bad)
    screen.setColor(150, 170, 190)
    screen.drawText(1, 2 + n * 7, label)
    if bad then screen.setColor(255, 70, 50) else screen.setColor(240, 245, 250) end
    screen.drawText(21, 2 + n * 7, text)
end

function onDraw()
    screen.setColor(8, 18, 30)
    screen.drawClear()
    local function eng(r, run) return run and string.format("%2d", math.floor(r + 0.5)) or "--" end
    row(0, "SPD", string.format("%.1fkn", spd * 1.944))
    row(1, "HDG", string.format("%03d", math.floor((v[3] % 1) * 360 + 0.5) % 360))
    row(2, "RPS", eng(v[4], b[1]) .. " " .. eng(v[5], b[2]), not (b[1] and b[2]))
    row(3, "TMP", string.format("%2d %2d", math.floor(v[6]), math.floor(v[7])), math.max(v[6], v[7]) > 100)
    row(4, "FUL", string.format("%d %d", math.floor(fl), math.floor(fr)), math.min(fl, fr) < 20)
    row(5, "BAT", string.format("%d%%", math.floor(bat * 100)), bat < 0.2)
    local ap = "OFF"
    if b[3] then ap = dist >= 1000 and string.format("%.1fkm", dist / 1000) or string.format("%dm", math.floor(dist)) end
    row(6, "AP", ap)
    row(7, "LIT", b[4] and "ON" or "OFF")
end
