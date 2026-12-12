-- Jeep instrument display (2x3 monitor): speed and gear large, bars for engine RPS and clutch,
-- fuel in litres. In: n1 engine rps, n2 clutch 0..1, n3 km/h, n4 gear, n5/n6 tank contents.

rps, clutch, kmh, gear, fuel = 0, 0, 0, 0, 0

function onTick()
    rps = input.getNumber(1)
    clutch = input.getNumber(2)
    kmh = input.getNumber(3)
    gear = input.getNumber(4)
    fuel = input.getNumber(5) + input.getNumber(6)
end

local function bar(x, y, w, h, frac, r, g, b)
    screen.setColor(40, 40, 40)
    screen.drawRectF(x, y, w, h)
    screen.setColor(r, g, b)
    screen.drawRectF(x, y, w * math.max(0, math.min(1, frac)), h)
end

function onDraw()
    local w, h = screen.getWidth(), screen.getHeight()
    local max_rps = property.getNumber("Max RPS")
    if max_rps == nil or max_rps <= 0 then max_rps = 18 end
    screen.setColor(0, 0, 0)
    screen.drawRectF(0, 0, w, h)

    -- Gear and speed.
    local g = gear < 0 and "R" or (gear == 0 and "N" or string.format("%d", gear))
    screen.setColor(255, 200, 60)
    screen.drawTextBox(2, 2, 16, 12, g, 0, 0)
    screen.setColor(255, 255, 255)
    screen.drawTextBox(18, 2, w - 20, 12, string.format("%3.0f km/h", math.abs(kmh)), 1, 0)

    -- Engine speed: green, amber near the limit, red at it.
    local f = rps / max_rps
    local r, gg = 60, 200
    if f > 0.8 then r, gg = 230, 160 end
    if f > 0.95 then r, gg = 230, 40 end
    screen.setColor(180, 180, 180)
    screen.drawText(2, 20, "RPS")
    bar(20, 20, w - 22, 6, f, r, gg, 40)
    screen.drawText(2, 30, string.format("%4.1f", rps))

    screen.setColor(180, 180, 180)
    screen.drawText(2, 40, "CLU")
    bar(20, 40, w - 22, 6, clutch, 60, 140, 230)

    screen.setColor(180, 180, 180)
    screen.drawText(2, 52, string.format("FUEL %4.0f L", fuel))
end
