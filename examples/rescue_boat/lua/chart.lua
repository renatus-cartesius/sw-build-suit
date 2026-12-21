-- Chart screen (3x3 monitor): north-up map with the boat, home and the autopilot's goal.
-- Inputs and behaviour: mc/chart.swmc, README.md.
x, y, h, hx, hy, gx, gy, dist, act, hom, arr, zoom = 0, 0, 0, 0, 0, 0, 0, 0, false, false, false, 1

local function fmt(m)
    if m >= 1000 then return string.format("%.1fkm", m / 1000) end
    return string.format("%dm", math.floor(m + 0.5))
end

function onTick()
    x, y, h = input.getNumber(1), input.getNumber(2), input.getNumber(3)
    hx, hy, gx, gy = input.getNumber(4), input.getNumber(5), input.getNumber(6), input.getNumber(7)
    dist = input.getNumber(8)
    act, hom, arr = input.getBool(1), input.getBool(2), input.getBool(3)
    -- Zoom (km across the screen) follows the goal's distance, from 0.5 km.
    local want = math.max(0.5, math.min(40, act and dist * 1.6 / 1000 or 1))
    zoom = zoom + (want - zoom) * 0.03
end

function onDraw()
    local w, hh = screen.getWidth(), screen.getHeight()
    local cx, cy = x, y
    if act then cx, cy = (x + gx) / 2, (y + gy) / 2 end
    screen.drawMap(cx, cy, zoom)
    local function p(wx, wy) return map.mapToScreen(cx, cy, zoom, w, hh, wx, wy) end
    local bx, by = p(x, y)
    local px, py = p(hx, hy)
    screen.setColor(40, 160, 255)
    screen.drawRectF(px - 1, py - 1, 3, 3)
    if act then
        local tx, ty = p(gx, gy)
        screen.setColor(255, 200, 0)
        screen.drawLine(bx, by, tx, ty)
        screen.drawCircle(tx, ty, 3)
    end
    -- The boat: a red arrow along the heading (turns clockwise from north; screen y is south).
    local a = h * 2 * math.pi
    local s, c = math.sin(a), math.cos(a)
    screen.setColor(255, 40, 40)
    screen.drawTriangleF(bx + s * 6, by - c * 6, bx - s * 3 - c * 3, by + c * 3 - s * 3,
        bx - s * 3 + c * 3, by + c * 3 + s * 3)
    screen.setColor(0, 0, 0, 170)
    screen.drawRectF(0, 0, w, 7)
    screen.drawRectF(0, hh - 7, w, 7)
    screen.setColor(255, 255, 255)
    local mode = "MANUAL"
    if act then mode = (arr and "HOLD " or (hom and "HOME " or "GOTO ")) .. fmt(dist) end
    screen.drawText(1, 1, mode)
    screen.drawText(1, hh - 6, string.format("HDG %03d", math.floor((h % 1) * 360 + 0.5) % 360))
    screen.drawTextBox(w - 33, hh - 6, 32, 5, string.format("%.1fkm", zoom), 1)
end
