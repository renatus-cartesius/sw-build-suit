-- Chart screen (3x3 monitor): north-up map with the boat, home and the autopilot's goal.
-- Inputs and behaviour: mc/chart.swmc, README.md.
x, y, h, hx, hy, gx, gy, dist, act, hom, arr, zoom = 0, 0, 0, 0, 0, 0, 0, 0, false, false, false, 1
rc, rx, ry = 0, {}, {}

local function fmt(m)
    if m >= 1000 then return string.format("%.1fkm", m / 1000) end
    return string.format("%dm", math.floor(m + 0.5))
end

function onTick()
    x, y, h = input.getNumber(21), input.getNumber(22), input.getNumber(23)
    hx, hy, gx, gy = input.getNumber(24), input.getNumber(25), input.getNumber(26), input.getNumber(27)
    dist = input.getNumber(28)
    act, hom, arr = input.getBool(1), input.getBool(2), input.getBool(3)
    local n=input.getNumber
    state,pick,more=n(2),n(16),n(17)>0
    eta,litres,metres=n(29),n(30),n(31)
    rc = math.floor(input.getNumber(3) + 0.5)
    if rc > 6 or rc < 0 then rc = 0 end
    output.setNumber(1, rc)
    for i = 1, rc do
        rx[i] = input.getNumber(4 + 2 * (i - 1))
        ry[i] = input.getNumber(5 + 2 * (i - 1))
    end
    -- Zoom (km across the screen) follows the goal's distance, from 0.5 km.
    local want = math.max(0.5, math.min(40, act and math.max(dist,metres) * 1.7 / 1000 or 1))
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
        -- Planned route: boat -> waypoint 1 -> ... -> goal.
        local lx, ly = bx, by
        if rc > 0 then
            for i = 1, rc do
                local wx, wy = p(rx[i], ry[i])
                if pick==2 then screen.setColor(90,255,210) else screen.setColor(255,200,0) end
                screen.drawLine(lx, ly, wx, wy)
                screen.drawCircle(wx, wy, 2)
                lx, ly = wx, wy
            end
            screen.setColor(255, 220, 80)
            screen.drawCircle(lx, ly, 3)
        else
            local tx,ty=p(gx,gy)
            screen.setColor(255,90,60)
            screen.drawCircle(tx,ty,3)
        end
    end
    -- The boat: a red arrow along the heading (turns clockwise from north; screen y is south).
    local a = h * 2 * math.pi
    local s, c = math.sin(a), math.cos(a)
    screen.setColor(255, 40, 40)
    screen.drawTriangleF(bx + s * 6, by - c * 6, bx - s * 3 - c * 3, by + c * 3 - s * 3,
        bx - s * 3 + c * 3, by + c * 3 + s * 3)
    local top,mid,low="MANUAL","", "2 PLAN  3 HOME"
    if act then
        top=({"SCANNING...","NO WATER PATH","LOW FUEL","SELECT","UNDER WAY"})[state] or "WAIT"
        low=state==1 and "WAIT FOR ROUTE" or "2 CANCEL"
        if state==2 then mid="SURVEY / RETRY" end
        if state>=4 then
            top=(hom and "HOME" or pick==1 and "A" or "B").." "..fmt(metres)
            mid=string.format("%d:%02d %.1fL",math.floor(eta/60),math.floor(eta%60),litres)
            low=state==4 and (more and "6 NEXT  2 GO" or "2 GO") or "SAILING 2 STOP"
        end
        if arr then top,mid,low="ARRIVED",fmt(dist),"2 CANCEL" end
    end
    screen.setColor(0,8,18,220)
    screen.drawRectF(0,0,w,8)
    screen.drawRectF(0,hh-16,w,16)
    screen.setColor(255,255,255)
    screen.drawText(2,2,top)
    screen.drawText(2,hh-15,mid)
    screen.setColor(100,235,255)
    screen.drawText(2,hh-7,low)
end
