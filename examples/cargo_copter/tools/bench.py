"""Build ground stands and an instrumented split-power flight prototype."""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

PROJECT = Path(__file__).resolve().parents[1]
ROOT = PROJECT.parents[1]
SWB = shutil.which("swb") or ROOT / "target/release/swb"
CORNERS = ("lf", "rf", "lr", "rr")


def edit(path, old, new):
    source = path.read_text()
    if source.count(old) != 1:
        raise ValueError(f"{path}: expected one occurrence of {old!r}")
    path.write_text(source.replace(old, new))


def instrument(base, src):
    # Raise each propeller one voxel and put a meter on the tee's outer branch.
    edit(src, "logger at (-9, 15, 1)", "logger at (-9, 15, 0)")
    mc = base / "mc/logger.swmc"
    edit(mc, "(6 x 3)", "(6 x 4)")
    for i, corner in enumerate(CORNERS):
        x, z = (17 if i % 2 else -17), (13 if i < 2 else -13)
        side = 1 if x > 0 else -1
        facing = "-z" if x > 0 else "+z"
        direction = "+" if side > 0 else "-"
        edit(src, f"prop_{corner} = aircraft_propeller at ({x}, 20, {z})",
             f"trans_t at ({x}, 20, {z}) facing {facing}\n"
             f"        meter_{corner} = torque_meter at ({x+side}, 20, {z}) up {direction}x\n"
             f"        prop_{corner} = aircraft_propeller at ({x}, 21, {z})")
        edit(src, "wire sensor.composite -> log.phys",
             f"wire meter_{corner}.rps_out_2 -> log.rps_{corner}\n    wire sensor.composite -> log.phys")
        edit(mc, "    script =", f"    in number rps_{corner} at ({i}, 3)\n    script =")
        edit(mc, "        input phys", f"        input phys\n        input rps_{corner} -> {(13,14,18,19)[i]}")
    lua = base / "lua/logger.lua"
    edit(lua, "r_rr,valid", "r_rr,rps_lf,rps_rf,rps_lr,rps_rr,valid")
    edit(lua, "31, 32 }", "31, 32, 13, 14, 18, 19 }")


def isolate_motors(src):
    # Same battery type as the original. Only the ground stand can spare this mass.
    for corner in CORNERS:
        x = -6 if corner[0] == "l" else 6
        z = 5 if corner[1] == "f" else -5
        edit(src, "    bat = battery_large",
             f"    supply_{corner} = battery_large at ({x}, 11, {z})\n"
             "    bat = battery_large")
        edit(src, f"wire bat.electric_store -> m_{corner}.electric",
             f"wire supply_{corner}.electric_store -> m_{corner}.electric")


def flight_supplies(src):
    # Three medium batteries per shaft. Keep all four banks off the avionics bus.
    for corner in CORNERS:
        x = -2 if corner[0] == "l" else 2
        z = 8 if corner[1] == "f" else 6
        bank = f"supply_{corner}"
        for i in range(3):
            edit(src, "    bat = battery_large",
                 f"    {bank}_{i} = battery_medium at ({x}, {15 + 2*i}, {z})\n"
                 "    bat = battery_large")
        edit(src, f"wire bat.electric_store -> m_{corner}.electric",
             f"wire {bank}_1.electric_store -> {bank}_0.electric_store\n"
             f"    wire {bank}_2.electric_store -> {bank}_0.electric_store\n"
             f"    wire {bank}_0.electric_store -> m_{corner}.electric")

    edit(src, "wire bat.charge -> log.charge", "wire supply_lf_0.charge -> log.charge")
    edit(src, "bat = battery_large at (0, 17, 8)", "bat = battery_medium at (0, 21, 8)")


def endurance_supply(src, geared=False):
    """Use one independent large store per shaft and keep the avionics bus separate."""
    edit(src, "bat = battery_large at (0, 17, 8)", "bat = battery_medium at (0, 15, 11)")
    edit(src, "wire bat.charge -> log.charge", "wire supply_lf_0.charge -> log.charge")
    for corner in CORNERS:
        side = -1 if corner[0] == "l" else 1
        z = 13 if corner[1] == "f" else -13
        bank_z = 7 if z > 0 else -4
        x = side * 17
        edit(src, "    bat = battery_medium",
             f"    supply_{corner}_0 = battery_large at ({side*7}, 11, {bank_z})\n"
             "    bat = battery_medium")
        edit(src, f"wire bat.electric_store -> m_{corner}.electric",
             f"wire supply_{corner}_0.electric_store -> m_{corner}.electric")
        if geared:
            mount = (f"fill block from ({side*15}, 16, {z}) to ({x}, 16, {z})\n"
                     f"        block at ({x}, 17, {z})\n"
                     f"        box_{corner} = modular_engine_gearbox_1x1 at ({x}, 19, {z}) up -y "
                     "{ gear_ratio_1 = 2 gear_ratio_2 = 1 }\n"
                     f"        m_{corner} = motor_small at ({x}, 18, {z})")
            edit(src, "    wire alt_gen.electric",
                 f"    wire fly.boost -> box_{corner}.gear_switch\n"
             f"    wire bat.electric_store -> box_{corner}.electric\n    wire alt_gen.electric")
        else:
            mount = (f"block at ({side*15}, 16, {z})\n"
                     f"        trans_straight at ({x}, 19, {z}) up +x\n"
                     f"        m_{corner} = motor_medium at ({x}, 17, {z})")
        edit(src, f"m_{corner} = motor_large at ({x}, 17, {z})", mount)


def prepare_stand(base, src):
    edit(src, 'hotkey_2_label = "Gear"', 'hotkey_2_label = "Gear"\n        hotkey_3_label = "Run or stop"')
    edit(src, "wire seat.axis_4   -> fly.ud", "wire seat.hotkey_4 -> mix.run")
    edit(src, "wire seat.axis_2   -> gear.ws", "")
    mc = base / "mc/mixer.swmc"
    edit(mc, "    out number t_lf", "    in bool run at (1, 2)\n    out number t_lf")
    edit(mc, "input landed -> 1", "input landed -> 1   input run -> 2")
    shutil.copy(PROJECT / "tools/bench.lua", base / "lua/mixer.lua")
    (base / "tests").mkdir()
    shutil.copy(PROJECT / "tools/bench.toml", base / "tests")


def shaft_control(base, src):
    mc = base / "mc/mixer.swmc"
    mixer = base / "lua/mixer.lua"
    edit(mc, 'property number "Throttle scale" = 0.73', 'property number "Hover RPS" = 16.3')
    edit(mc, 'property number "Lead" = 0.3', 'property number "Lead" = 0.08')
    edit(mc, '"Tilt P" = 0.12', '"Tilt P" = 0.18')
    edit(mc, '"Tilt D" = 0.3', '"Tilt D" = 0.24')
    edit(base / "mc/flight.swmc", '"Yaw gain" = 0.7', '"Yaw gain" = 0.8')
    edit(base / "mc/flight.swmc", '"Lift D" = 0.04', '"Lift D" = 0.03')
    edit(base / "mc/flight.swmc", '"Climb speed" = 4', '"Climb speed" = 3.8')
    for i, corner in enumerate(CORNERS):
        edit(mc, "    out number t_lf", f"    in number rps_{corner} at ({i+1}, 2)\n    out number t_lf")
        edit(mc, "        input landed", f"        input rps_{corner} -> {13+i}\n        input landed")
        edit(src, "wire sensor.composite -> log.phys",
             f"wire meter_{corner}.rps_out_2 -> mix.rps_{corner}\n    wire sensor.composite -> log.phys")
    edit(src, 'hotkey_2_label = "Gear"', 'hotkey_2_label = "Gear"\n        hotkey_3_label = "Shaft check"')
    edit(src, "wire fly.landed -> mix.landed", "wire fly.landed -> mix.landed\n    wire seat.hotkey_4 -> mix.check")
    edit(mc, "    out number t_lf", "    in bool check at (5, 2)\n    out number t_lf")
    edit(mc, "        input landed", "        input check -> 2\n        input landed")
    code = mixer.read_text()
    code = code[code.index("local FX ="):]
    code = code.replace("function onTick()", "local pulse, last, paired, bad = -1, false, false, 0\nfunction onTick()")
    code = code.replace("iB + eB * ki", "iB * 0.995 + eB * ki")
    code = code.replace("kp * eB + kd * g(8)", "kp * eB + 1.3 * kd * g(8)")
    mixer.write_text(code[:code.index("  -- Motor throttles:")] + """  -- At fixed pitch, target speed is proportional to the square root of lift.
  local hover = P("Hover RPS", 16.3)
  -- Preserve differential authority while an unpowered shaft coasts down.
  local avg = (g(13) + g(14) + g(15) + g(16)) / 4
  -- Ground check: one short pulse per shaft. A second press cancels.
  local key = input.getBool(2)
  if key and not last then
    pulse = landed and pulse < 0 and avg < 1 and 0 or -1
  end
  last = key
  if on or pulse >= 480 then pulse = -1 end
  local test = pulse >= 0 and pulse % 120 < 36 and math.floor(pulse / 120) + 1 or 0
  if pulse >= 0 then pulse = pulse + 1 end
  f = math.max(f, 0.42 * (math.max(0, avg - 0.6) / hover)^2)
  f = math.min(f, math.max(0.52, 0.65 - math.abs(cA) - 0.8 * math.abs(cB)))
  -- A persistent diagonal mismatch is outside the pitch and roll commands.
  local mismatch = math.abs(g(13) - g(15) - g(14) + g(16))
  bad = on and mismatch > 0.6 and bad + 1 or 0
  paired = on and (paired or bad >= 3)
  output.setBool(1, paired)
  for i = 1, 4 do
    local left = paired and (i == 1 or i == 3)
    local shaft = left and (g(13) + g(15)) / 2 or g(12 + i)
    local pitch = left and 0 or (paired and 2 or 1) * cA * FZ[i]
    local u = clamp(f + pitch - cB * FX[i], 0.02, 0.65)
    local target = math.min(19.85, hover * math.sqrt(u / 0.42))
    local drive = 0.0055 * target + 0.12 * (target - shaft)
    output.setNumber(i, on and f > 0 and clamp(drive, 0, 0.85) or (test == i and 0.2 or 0))
  end
""" + code[code.index("  -- Servo targets"):])
    edit(mixer, '    iA, iB = 0, 0', '    iA, iB, lp[1], lp[2] = 0, 0, 0, 0')
    # Reuse the raw Euler roll/pitch slots. Keep both direct tilt channels.
    logger = base / "mc/logger.swmc"
    lua = base / "lua/logger.lua"
    for name, pos, kind, channel, source in (
        ("ws", "4, 3", "number", 4, "seat.axis_2"),
        ("lr", "5, 3", "number", 6, "seat.axis_1"),
        ("landed", "5, 2", "bool", 2, "fly.landed"),
    ):
        edit(logger, "    script =", f"    in {kind} {name} at ({pos})\n    script =")
        edit(logger, "        input phys", f"        input phys\n        input {name} -> {channel}")
        edit(src, "wire sensor.composite -> log.phys",
             f"wire {source} -> log.{name}\n    wire sensor.composite -> log.phys")
    edit(lua, "y,roll,yaw,pitch,", "y,ws,yaw,lr,")
    edit(lua, "rps_rr,valid", "rps_rr,valid,landed,avg_rps")
    edit(lua, "  async.httpGet", "  t[#t + 1] = input.getBool(2) and 1 or 0\n  t[#t + 1] = (input.getNumber(13)+input.getNumber(14)+input.getNumber(18)+input.getNumber(19))/4\n  async.httpGet")
    # Reuse the two vector target ports for mode and the battery alarm.
    edit(mc, "    out number t_lf", "    out bool paired at (5, 3)\n    out number t_lf")
    edit(mc, "    t_lf = script", "    paired = script.bool[1]\n    t_lf = script")
    edit(logger, "in number    vec_l at (3, 1)", "in bool paired at (3, 1)")
    edit(logger, "in number    vec_r at (4, 1)", "out bool low at (4, 1)")
    edit(logger, "input vec_l -> 28  input vec_r -> 29", "input paired -> 3")
    edit(logger, "    }\n}", "    }\n    low = script.bool[1]\n}")
    edit(src, "wire mix.vec_l  -> log.vec_l", "wire mix.paired -> log.paired")
    edit(src, "wire mix.vec_r  -> log.vec_r", "wire log.low -> alert.buzzer")
    edit(src, "    bat = battery_medium", "    alert = buzzer at (0, 15, 14)\n    bat = battery_medium")
    edit(src, "wire bat.electric_store -> sensor.electric",
         "wire bat.electric_store -> alert.electric\n    wire bat.electric_store -> sensor.electric")
    for corner in ("rf", "lr", "rr"):
        edit(src, f"vec_{corner}.current_rotation -> log.r_{corner}",
             f"supply_{corner}_0.charge -> log.charge_{corner}")
        logger.write_text(logger.read_text().replace("r_" + corner, "charge_" + corner))
    edit(lua, "vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr", "charge_lf,r_lf,charge_rf,charge_lr,charge_rr")
    edit(lua, "27, 28, 29, 30", "27, 30")
    edit(lua, "landed,avg_rps", "landed,avg_rps,paired,min_charge,low")
    edit(lua, "  if wait > 0", """  local g = input.getNumber
  local q = math.min(g(30), g(3), g(31), g(32))
  local low = n > 120 and not input.getBool(2) and q < 0.35
  output.setBool(1, low and n % 300 < 20)
  if wait > 0""")
    edit(lua, "  async.httpGet", """  t[#t+1] = input.getBool(3) and 1 or 0
  t[#t+1] = q
  t[#t+1] = low and 1 or 0
  async.httpGet""")
    # Session 24: 0.3 throttle reaches ~19 RPS in 3 s. Coasting halves RPS in ~5 s.
    config = base / "swb.toml"
    config.write_text(config.read_text().split("[sim]")[0] + """[sim]
ground = 0.0
inertia_scale = 0.65

[sim.propeller]
motor_max_rps = 20.0
prop_accel = 27.0
prop_coast = 0.15
fan_delay = 0.03
motor_tau = 0.03
prop_thrust_k = 94.0
""")


def lift_drive(base, src):
    with (base / "swb.toml").open("a") as config:
        config.write("\ngearbox_a_fast = 1.0\n")
    # Arrow toward the motor. The LF meters measure both sides of the box.
    # Select the ratio on the ground and keep it through any in-flight release.
    flight = base / "mc/flight.swmc"
    edit(base / "lua/flight.lua", "    -- Arrows set a climb speed; released, hold where the climb stops.\n", "")
    edit(flight, "    out bool   carrying", "    out bool boost at (5, 4)\n    out bool   carrying")
    edit(flight, "    carrying = script.bool[3]", "    carrying = script.bool[3]\n    boost = script.bool[4]")
    edit(base / "lua/flight.lua", "  if landed then\n    iV", "  if landed then\n    boost = input.getBool(2)\n    iV")
    edit(base / "lua/flight.lua", "  output.setBool(1, mag)", "  output.setBool(4, boost)\n  output.setBool(1, mag)")
    for corner in CORNERS:
        x = -17 if corner[0] == "l" else 17
        z = 13 if corner[1] == "f" else -13
        arm_x, arm_z = (-4 if x < 0 else 4), (12 if z > 0 else -12)
        edit(src, f"mag_{corner} = magall at ({arm_x}, 10, {arm_z})",
             f"block at ({arm_x}, 10, {arm_z}) paint #555555\n"
             f"        mag_{corner} = magall at ({arm_x}, 9, {arm_z})")
        outboard = -18 if x < 0 else 18
        edit(src, f"trans_t at ({x}, 20, {z})",
             ('trans_t at (-17, 20, 13) facing +z\n        input_lf = torque_meter at (-18, 20, 13) up -x'
              if corner == "lf" else f"trans_straight at ({x}, 20, {z}) up +x") +
             f"\n        box_{corner} = modular_engine_gearbox_1x1 at ({x}, 21, {z}) up -y "
             "{ gear_ratio_1 = 1 gear_ratio_2 = 2 }\n"
             f"        trans_t at ({x}, 22, {z})")
        edit(src, f"meter_{corner} = torque_meter at ({outboard}, 20, {z})", f"meter_{corner} = torque_meter at ({outboard}, 22, {z})")
        edit(src, f"aircraft_propeller at ({x}, 21, {z})", f"aircraft_propeller at ({x}, 23, {z})")
        edit(src, "    wire alt_gen.electric",
             f"    wire fly.boost -> box_{corner}.gear_switch\n"
             f"    wire bat.electric_store -> box_{corner}.electric\n    wire alt_gen.electric")
    mixer = base / "lua/mixer.lua"
    mc = base / "mc/mixer.swmc"
    edit(mc, "    out number vec_l at (3, 3)", "    in bool boost at (3, 3)")
    edit(mc, "    vec_l = script.out[10]\n", "")
    edit(mc, "        input check", "        input boost -> 3\n        input check")
    edit(src, "wire fly.landed -> mix.landed", "wire fly.boost -> mix.boost\n    wire fly.landed -> mix.landed")
    edit(mc, "(6 x 5)", "(6 x 6)")
    edit(src, "flight at (-9, 15, 9)", "flight at (-9, 15, 10)")
    for i, corner in enumerate(CORNERS[1:]):
        edit(mc, "    out number pitch ", f"    out number pitch_{corner} at ({i}, 5)\n    out number pitch ")
        edit(mc, "    pitch = script", f"    pitch_{corner} = script.out[{12+i}]\n    pitch = script")
        edit(src, f"mix.pitch -> prop_{corner}", f"mix.pitch_{corner} -> prop_{corner}")
    code = mixer.read_text()
    start = code.index("  f = math.max(f, 0.42")
    end = code.index("  -- Servo targets", start)
    code = code[:start] + (PROJECT / "tools/lift_control.lua").read_text() + code[end:]
    mixer.write_text("\n".join(line for line in code.splitlines() if not line.lstrip().startswith(("--", "output.setNumber(9,"))) + "\n")
    edit(flight, '"Stop lead" = 1.5', '"Stop lead" = 0.9')
    edit(base / "lua/flight.lua", "math.abs(vy) < 0.2) and gnd", "f < (input.getBool(2) and 0.48 or 0.36) and math.abs(vy) < 0.3) and gnd")
    edit(src, "bat = battery_medium at (0, 21, 8)", "bat = battery_medium at (0, 19, 2)")
    for corner in CORNERS:
        x = -2 if corner[0] == "l" else 2
        z = 8 if corner[1] == "f" else 6
        bank = f"supply_{corner}"
        edit(src, f"    {bank}_0 =", f"    {bank}_3 = battery_medium at ({x}, {z+9}, 2)\n    {bank}_0 =")
        edit(src, f"    wire {bank}_1.", f"    wire {bank}_3.electric_store -> {bank}_0.electric_store\n    wire {bank}_1.")
    logger = base / "mc/logger.swmc"
    edit(logger, "(6 x 4)", "(6 x 5)")
    edit(logger, "    script =", "    in bool boost at (5, 4)\n    script =")
    edit(logger, "        input phys", "        input boost -> 8\n        input phys")
    edit(src, "wire sensor.composite -> log.phys", "wire fly.boost -> log.boost\n    wire sensor.composite -> log.phys")
    edit(logger, "    script =", "    in number motor_lf at (4, 4)\n    script =")
    edit(logger, "        input phys", "        input motor_lf -> 28\n        input phys")
    edit(src, "wire sensor.composite -> log.phys",
         "wire input_lf.rps_out_2 -> log.motor_lf\n    wire sensor.composite -> log.phys")
    edit(src, "logger at (-9, 15, 0)", "logger at (-9, 15, -1)")
    edit(src, "sensorchip at (-9, 15, -4)", "sensorchip at (-9, 15, -5)")
    edit(logger, "in number    r_lf", "in number    ud")
    edit(logger, "input r_lf -> 1", "input ud -> 1")
    edit(src, "wire vec_lf.current_rotation -> log.r_lf", "wire seat.axis_4 -> log.ud")
    for i, corner in enumerate(CORNERS):
        edit(logger, "    script =", f"    in bool mag_{corner} at ({i}, 4)\n    script =")
        edit(logger, "        input phys", f"        input phys\n        input mag_{corner} -> {4+i}")
        edit(src, "wire sensor.composite -> log.phys",
             f"wire mag_{corner}.connected -> log.mag_{corner}\n    wire sensor.composite -> log.phys")
    lua = base / "lua/logger.lua"
    edit(lua, "charge_lf,r_lf,", "charge_lf,ud,")
    edit(lua, "min_charge,low'", "min_charge,low,mag_lf,mag_rf,mag_lr,mag_rr,motor_lf,boost'")
    edit(lua, "  async.httpGet", "  for i=4,7 do t[#t+1] = input.getBool(i) and 1 or 0 end\n  t[#t+1] = input.getNumber(28)\n  t[#t+1] = input.getBool(8) and 1 or 0\n  async.httpGet")
    for test in (base / "tests").glob("*.toml"):
        if "mass = 1392" in test.read_text():
            test.write_text(test.read_text().replace("mass = 1392", "mass = 1400"))


def medium_drive(base, src):
    # Retain Lift's bank capacity and propeller positions for comparison.
    for corner in CORNERS:
        side = -1 if corner[0] == "l" else 1
        x, z = side*17, 13 if corner[1] == "f" else -13
        edit(src, f"m_{corner} = motor_large at ({x}, 17, {z})",
             f"block at ({side*15}, 16, {z})\n"
             f"        trans_straight at ({x}, 19, {z}) up +x\n"
             f"        m_{corner} = motor_medium at ({x}, 17, {z})")
        for i in range(3):
            old_z = 8 if z>0 else 6
            new_z = 15 if z>0 else -3
            if i==0:
                edit(src, f"    supply_{corner}_0 =", f"    block at ({side*10}, 15, {new_z})\n    supply_{corner}_0 =")
            edit(src, f"supply_{corner}_{i} = battery_medium at ({side*2}, {15+2*i}, {old_z})",
                 f"supply_{corner}_{i} = battery_medium at ({side*10}, {16+2*i}, {new_z})")
    edit(base / "mc/flight.swmc", '"Lift D" = 0.03', '"Lift D" = 0.018')
    edit(base / "mc/flight.swmc", '"Lift P" = 0.05', '"Lift P" = 0.037')
    edit(base / "mc/mixer.swmc", '"Tilt D" = 0.24', '"Tilt D" = 0.19')
    edit(base / "swb.toml", "prop_accel = 27.0", "prop_accel = 18.0")
    edit(base / "mc/flight.swmc", '"Hover lift" = 0.46', '"Hover lift" = 0.335')
    edit(base / "mc/flight.swmc", '"Yaw gain" = 0.8', '"Yaw gain" = 0.57')
    edit(base / "lua/flight.lua", "    -- Turn keys: turn rate; released, hold heading.\n", "")
    edit(base / "lua/flight.lua", 'ws * P("Max speed", 15)', 'ws * (boost and 10 or P("Max speed", 15))')
    edit(base / "lua/mixer.lua", 'local eA, eB =', 'if input.getBool(3) then kd = 0.26 end\n    local eA, eB =')
    edit(base / "lua/flight.lua", "    -- would excite the fans' lag and dead time.", "")
    edit(base / "lua/flight.lua", "    local z0,", "    if boost then am,ki,kv = 0.16,ki*0.4,kv*0.65 end\n    local z0,")
    mixer = base / "lua/mixer.lua"
    code = mixer.read_text()
    mixer.write_text(code[:code.index("  local cargo =")] +
                     (PROJECT / "tools/medium_control.lua").read_text() +
                     code[code.index("  local vl, vr ="):])


def calibrated_drive(base):
    cfg = base / "swb.toml"
    edit(cfg, "prop_accel = 18.0", "prop_accel = 37.5")
    edit(cfg, "prop_coast = 0.15", "prop_coast = 0.095\nprop_coast_cubic = 0.00045")
    edit(cfg, "fan_delay = 0.03", "fan_delay = 0.0")
    edit(cfg, "motor_tau = 0.03", "motor_tau = 0.0167")


def damped_drive(base):
    calibrated_drive(base)
    mixer = base / "lua/mixer.lua"
    # Both a per-tick alternation and one every three ticks cancel at lag 3.
    edit(mixer, "function onTick()", "local hist, slot = {{},{},{}}, 1\nfunction onTick()")
    edit(mixer, "  local cargo =", "  slot = slot%3+1\n  local cargo =")
    edit(mixer, "    local speed = g(12+i)", """    local raw = g(12+i)
    local speed = (raw + (hist[slot][i] or raw))*0.5
    hist[slot][i] = raw""")
    edit(mixer, "(cargo and 0.010 or 0.0083)*target + 0.15*(target-speed)",
         "(cargo and 0.008 or 0.0055)*target + 0.05*(target-speed)")


def steady_drive(base):
    mixer = base / "lua/mixer.lua"
    # Isolated discontinuities above the measured acceleration envelope get
    # a bounded correction. Repeated spikes belong to the three-tick filter.
    edit(mixer, "local hist, slot", "local track = {{},{},{},{}}\nlocal hist, slot")
    edit(mixer, "    hist[slot][i] = raw", """    hist[slot][i] = raw
    local h=track[i]
    local jump=raw-(h.prev or raw)
    h.prev=raw
    h.off=on and (h.off or 0)*0.9998 or 0
    if math.abs(jump)>0.35 then
      h.step=on and speed>12 and math.abs(jump)>0.8 and math.abs(jump)<=1.8 and (h.age or 0)>6 and jump or 0
      h.age=0
    end
    h.age=(h.age or 0)+1
    if on and h.age==5 then h.off=clamp(h.off+(h.step or 0),-1.8,1.8) end
    speed=speed-h.off""")
    edit(mixer, "nominal*0.9", "nominal*(cargo and 0.9 or 0.96)")
    edit(mixer, "1.3 * kd", "(input.getBool(3) and 1.3 or 1.4) * kd")
    # Build 84 held 15 RPS even at full climb. Use a bounded speed schedule
    # and unwind on descent instead of accumulating lift against the ground.
    edit(mixer, "local nominal = cargo and 18.5 or 15.0", """rpm = rpm or 15
  local goal = math.max(rpm,clamp(15+40*(f-0.425),15,18.5))
  if f<0.31 then goal=math.max(15,math.min(rpm-0.012,16.6)) end
  if rpm>15.5 and f>0.345 then goal=math.max(goal,16.5) end
  rpm = on and rpm+clamp(goal-rpm,-0.025,0.025) or 15
  local nominal = cargo and 18.5 or rpm""")
    edit(base / "lua/flight.lua", "DT, -0.1, 0.3)", "DT, -0.1, 0.08)")
    # Keep measured velocity out of the reference ramp. Otherwise a large
    # drift drags the setpoint along and turns braking into acceleration.
    flight = base / "lua/flight.lua"
    edit(flight, "vzt = clamp(ramp(vzt,", "vzt = ramp(vzt,")
    edit(flight, "ac), vz - 6, vz + 6)", "ac)")
    edit(flight, "vxt = clamp(ramp(vxt,", "vxt = ramp(vxt,")
    edit(flight, "ac), vx - 6, vx + 6)", "ac)")
    edit(mixer, "  -- roll share (right side positive)", "")
    edit(mixer, "  -- pitch share (front positive)", "")
    # In boosted unloaded flight the pitch correction alone did not arrest
    # lateral drift. Give the low side additional shaft speed, limited per side.
    edit(mixer, "    local target = nominal + delta", """    local roll = clamp(1.5*(g(6)-g(3)+0.48*g(8)),-0.65,0.65)
    local w = clamp((avg-15.7)*1.5,0,1)
    local trim = cargo and 0 or (w*roll+(1-w)*clamp(0.35*g(8),-0.12,0.12))*FX[i]
    local target = nominal + delta - trim""")
    # Sample both phases observed in the Cal recording during normal flight.
    edit(base / "lua/logger.lua", "n % 6 ~= 0", "n % 3 ~= 0")


def calibration(base, src):
    tools = PROJECT / "tools/replay"
    edit(src, 'hotkey_3_label = "Shaft check"', 'hotkey_3_label = "Calibration start / abort"')
    edit(src, "seat.hotkey_2 -> fly.mag_key", "seat.hotkey_4 -> fly.mag_key")
    flight = base / "lua/flight.lua"
    code = flight.read_text()
    code = code[:code.index("  local k = input.getBool(1)")] + (tools / "calibrate.lua").read_text() + code[code.index("  if landed then"):]
    flight.write_text("\n".join(line for line in code.splitlines() if not line.lstrip().startswith("--")) + "\n")
    mixer = base / "lua/mixer.lua"
    edit(mixer, "  local key = input.getBool(2)", """  local key = input.getBool(2)
  if key and not last and frame then pulse=-1 end
  if key and not last and not frame then frame=0 end
  if frame then frame=frame+1 end
  local rec = frame and frame<=1800 and frame%3==1
  local row = {frame}
  if rec then
    for i=1,16 do row[#row+1]=string.format("%.5f",g(i)) end
  end""")
    edit(mixer, "  if key and not last then", "  if key and not last and frame==1 then")
    edit(mixer, "    output.setNumber(i, on and f>0 and clamp(drive,0,1) or (test==i and 0.2 or 0))",
         "    local gas = on and f>0 and clamp(drive,0,1) or (test==i and 0.2 or 0)\n    output.setNumber(i,gas)")
    edit(mixer, "    output.setNumber(i==1 and 9 or i+10, on and f>0 and clamp(blade,-0.1,0.6) or 0)",
         """    local pitch = on and f>0 and clamp(blade,-0.1,0.6) or 0
    output.setNumber(i==1 and 9 or i+10,pitch)
    if rec then
      row[#row+1]=string.format("%.5f",gas)
      row[#row+1]=string.format("%.5f",pitch)
    end""")
    edit(mixer, "  local vl, vr =", """  if rec then async.httpGet(8765,"/log_cargo_mix?d="..table.concat(row,",")) end
  local vl, vr =""")
    # Standard flight scenarios expect a pilot. Cal accepts only the one-shot trigger.
    shutil.copy(tools / "calibrate.toml", base / "tests")
    shutil.copy(tools / "calibrate_abort.toml", base / "tests")


def dashboard(base, src):
    panel = PROJECT / "tools/panel"
    shutil.copy(panel / "dashboard.lua", base / "lua")
    shutil.copy(panel / "dashboard.swmc.in", base / "mc/dashboard.swmc")
    edit(src, 'import "../mc/flight.swmc"', 'import "../mc/dashboard.swmc" as dashboard\nimport "../mc/flight.swmc"')
    edit(src, "    wire alt_gen.electric", (panel / "layout.swbl.in").read_text() + "    wire alt_gen.electric")


def generate(base, variant):
    for folder in ("src", "mc", "lua"):
        shutil.copytree(PROJECT / folder, base / folder)
    shutil.copy(PROJECT / "swb.toml", base)
    src = base / "src/cargo_copter.swbl"
    names = {"Flight": "Cargo Flight Split", "Endurance": "Cargo Endurance", "Lift": "Cargo Lift", "Medium": "Cargo Medium", "Cal": "Cargo Cal", "Damped": "Cargo Damped", "Steady": "Cargo Steady"}
    name = names.get(variant, "Cargo Bench " + variant)
    project = name.lower().replace(" ", "_")
    edit(base / "swb.toml", 'name = "cargo_copter"', f'name = "{project}"')
    edit(src, 'vehicle "Cargo Copter"', f'vehicle "{name}"')
    if variant in names:
        if variant in ("Flight", "Lift", "Medium", "Cal", "Damped", "Steady"):
            flight_supplies(src)
        else:
            endurance_supply(src)
        if variant == "Cal":
            (base / "tests").mkdir()
        else:
            shutil.copytree(PROJECT / "tests", base / "tests")
    else:
        prepare_stand(base, src)
    if variant != "Direct":
        instrument(base, src)
    if variant in names:
        shaft_control(base, src)
        dashboard(base, src)
        if variant != "Cal":
            shutil.copy(PROJECT / "tools/hover.toml", base / "tests")
            shutil.copy(PROJECT / "tools/shaft_check.toml", base / "tests")
            shutil.copy(PROJECT / "tools/charge_alarm.toml", base / "tests")
    if variant in ("Flight", "Lift", "Medium", "Cal", "Damped", "Steady"):
        edit(base / "mc/flight.swmc", '"Hover lift" = 0.42', '"Hover lift" = 0.424')
    if variant in ("Lift", "Medium", "Cal", "Damped", "Steady"):
        lift_drive(base, src)
        if variant != "Cal":
            hover = base / "tests/hover.toml"
            hover.write_text(hover.read_text().replace("vehicle.y < 20", "vehicle.y < 8")
                             .replace('always = [', 'always = ["flight.boost == 0", '))
        edit(base / "mc/flight.swmc", '"Hover lift" = 0.424', '"Hover lift" = 0.46')
        edit(base / "mc/flight.swmc", '"Cargo lift" = 0.14', '"Cargo lift" = 0.13')
        if variant != "Cal":
            shutil.copy(PROJECT / "tools/lift_1400.toml", base / "tests")
    if variant in ("Medium", "Cal", "Damped", "Steady"):
        medium_drive(base, src)
    if variant == "Cal":
        calibration(base, src)
    if variant in ("Damped", "Steady"):
        damped_drive(base)
    if variant == "Steady":
        steady_drive(base)
    if variant == "Endurance":
        # Heavier prototype. The Medium acceleration is an estimate pending a shaft log.
        for chip, prop, old, new in [
            ("flight", "Hover lift", 0.42, 0.565), ("flight", "Speed gain", 0.015, 0.01),
            ("flight", "Speed I", 0.003, 0.001), ("flight", "Stop lead", 1.5, 0.9),
            ("flight", "Climb speed", 3.8, 4),
            ("mixer", "Tilt P", 0.18, 0.12), ("mixer", "Tilt D", 0.24, 0.19),
            ("mixer", "Tilt I", 0.05, 0.015), ("mixer", "Blade pitch", 0.23, 0.28),
        ]:
            edit(base / f"mc/{chip}.swmc", f'"{prop}" = {old}', f'"{prop}" = {new}')
        edit(base / "lua/mixer.lua", "mismatch > 0.6", "mismatch > 1.5")
        edit(base / "lua/mixer.lua", "bad >= 3", "bad >= 6")
        edit(base / "lua/mixer.lua", "clamp(drive, 0, 0.85)", "clamp(drive, 0, 1)")
        edit(base / "swb.toml", "prop_accel = 27.0", "prop_accel = 18.0")
    if variant == "Geared":
        endurance_supply(src, geared=True)
        dashboard(base, src)
        # Keep the four individual pulses. Run the final common stage at full load.
        lua = base / "lua/mixer.lua"
        edit(lua, "t % 360 < 180", "(stage == 5 or t % 360 < 180)")
        edit(lua, "and 0.3 or 0", "and (stage == 5 and 1 or 0.3) or 0")
    if variant == "Split":
        isolate_motors(src)
    return src, project


def build(base, variant, server, update=False):
    src, project = generate(base, variant)
    subprocess.run([SWB, "build", src, "-o", ROOT / "out/bench"], cwd=ROOT, check=True)
    subprocess.run([SWB, "test", base], cwd=ROOT, check=True)

    if server:
        cli = [SWB, "--server", server]
        if update:
            # Generated trees start without sync metadata. Keep the server hashes
            # for conflict detection without replacing the newly tested sources.
            with tempfile.TemporaryDirectory() as previous:
                subprocess.run([*cli, "pull", previous, "-p", project], cwd=ROOT, check=True)
                shutil.copytree(Path(previous) / ".swb", base / ".swb")
        subprocess.run([*cli, "build", "--remote", base, "-p", project, "-o", ROOT / "out/bench"], cwd=ROOT, check=True)
        subprocess.run([*cli, "project", "builds", project], cwd=ROOT, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", help="Also publish selected stands to this SWB server")
    parser.add_argument("--variant", choices=("Direct", "RPS", "Split", "Flight", "Endurance", "Geared", "Lift", "Medium", "Cal", "Damped", "Steady"))
    parser.add_argument("--update", action="store_true", help="Refresh an existing generated project")
    args = parser.parse_args()
    for variant in ([args.variant] if args.variant else ["Direct", "RPS", "Split"]):
        with tempfile.TemporaryDirectory() as tmp:
            build(Path(tmp), variant, args.server, args.update)
