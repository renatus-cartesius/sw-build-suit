# Handoff notes for an AI agent

This is the context for picking up this work on another PC. Read [README.md](README.md) for the commands.

## Goal

The user plays **Stormworks: Build and Rescue** and is debugging a home-built quadcopter called **bird1**. It cannot hold altitude: it hops, oscillates, and in one test it flipped. The work so far:

1. Made logging copies of the vehicle, whose script sends telemetry over HTTP to `telemetry_server.py`.
2. Collected two flights: `flight_log.csv` (v1) and `flight_log_v2.csv` (v2).
3. Built `stormsim`, a simulator calibrated on those logs, with a light 3D viewer.
4. Started tuning a new controller script, v3, in the simulator.

**Next steps:**

- Finish the v3 tuning (see "Status" at the end).
- Put v3 into a new vehicle copy (`bird1_log_v3`).
- Have the user fly it in the game with the telemetry server running.
- Compare the log with the simulator (`replay --with-sim`) and recalibrate with the new log.

## Rules the user's setup needs

- **Never overwrite the user's original vehicles.** `bird1.xml` is the original. Always write a new copy (`bird1_log`, `bird1_log_v2`, ...), with its own `.png` thumbnail copied from the original.
- Game vehicle folder: `%APPDATA%\Stormworks\data\vehicles\`. Game install, by default: `C:\Program Files (x86)\Steam\steamapps\common\Stormworks`.
- Copies of `bird1.xml`, `bird1_log.xml` and `bird1_log_v2.xml` are in `vehicles\` in this archive.
- To control the game, use computer use, granting the app by its full exe path (`...\Stormworks\stormworks64.exe`); the app name did not resolve. Walking around in the game to find the workbench did not work well. It is easier to ask the user to load and spawn a vehicle. In the vehicle editor, the toolbar's Open button lists saved vehicles.

## The vehicle (bird1)

- 239 components, 208 of them plain blocks. Mass is about 2299 (from definitions: block 1, fan_large 10, motor_medium 100, battery_large 800, seat 24).
- Four `fan_large` (7×1×7 voxels, thrust axis +y), each driven by a `motor_medium` whose RPS node touches the fan's RPS node. The fans sit about 4.3–4.5 m from the centre on ±x and ±z.
- **"Copter Brain" microcontroller:**
  - The Lua script outputs m1..m4. Each is multiplied by a **constant 0.14**, clamped to 0..1, and sent to the motors. So the motor throttle is 0.14 × the script value.
  - Script outputs: m1 → +x fan, m2 → +z fan, m3 → −x fan, m4 → −z fan.
  - Inputs: the physics sensor composite on channels 1–14. A composite write at offset 17 adds ch18 = target altitude (throttle lever 0–300, starts at 20, through a `x*1` function gate), ch19 = altimeter, and ch20–23 = properties kd_att, kd_alt, ki_att, ki_alt.
- The original script is in bird1.xml and is more than 4096 characters. The logging versions are `copter_logging.lua` (v1, same control as the original) and `copter_logging_v2.lua`.

## Facts established from the logs (verified)

- **Physics sensor composite:**
  - ch1–3: position (x east, y up, z north).
  - ch4–6: euler angles in radians. Roll (ch4) > 0 lowers the +z side, yaw (ch5) is heading, pitch (ch6) > 0 raises the +x side.
  - ch7–9: velocity in the **body frame**.
  - ch10–12: angular rates in **revolutions per second**, not rad/s. Their signs match d(angle)/dt.
  - ch13: speed.
  - ch14: angular speed.
- **The original scripts used the gyro as if it were rad/s, so their D term was about 6× too weak.** v3 multiplies by 2π.
- **Ground:** at O'Neill Airbase the tarmac is about 16.77 m above sea level, and the altimeter reads 18.64 on the ground. So the default target of 20 is only **1.36 m above the ground**. Use a target of about 30 for tests (about 11 m up).
- **v1** (original gains): hops 0–2.3 m above the ground, with throttle bang-bang between 0 and 1 (about 42% of the time at 0, 34% at 1) and a cycle of about 2 s.
- **v2** (kd_alt 0.25, ki_alt 0.1, hover 0.45, throttle 0.15–0.85):
  - Sat on the ground for 9 s at script throttle 0.611, then shot up 3.8 m.
  - Then oscillated with growing tilt and **flipped at about 36–42 s**. It still lay flipped in the game when this session ended.
- **The fans spool slowly**, which is the main source of trouble. Spin-up is about 0.5–2 s and spin-down is about 1–2 s. The hover throttle is uncertain: script output 0.46 (calibration fit) to 0.62 (v2's wait on the ground suggests this). An altitude integral is needed to find it.

## The simulator (`stormsim/`)

| file | role |
| --- | --- |
| `definitions.py` | Parses the game's part definitions with regex (they are not strict XML). Writes them to `parts_cache.json`, so the simulator works without the game. `STORMWORKS_DIR` overrides the game folder. |
| `vehicle.py` | Vehicle XML → components, rotations and logic wires. See the format notes below. |
| `mc.py` | Microcontroller: logic blocks plus Lua via `lupa.lua53`, with `input`, `output`, `property`, `async.httpGet` and stub `screen`/`map`. |
| `physics.py` | One rigid body: point-mass inertia, fan spool model, drag, and ground contact by spheres on the voxels. |
| `sim.py` | 60 Hz tick loop with part behaviours: sensors, lever, toggle, function gate, constants, seat, motors → fans. Captures HTTP so a simulated script writes the same CSV layout as the game. |
| `calibrate.py` | Multiple-shooting fit of the fan model and attitude dynamics to logs, written to `params.json`. |
| `viewer.py` + `viewer.html` | 3D replay (one self-contained HTML file) and live mode (local server on port 8770). The canvas is mirrored in z because the game's world is left-handed. |
| `__main__.py` | The command line: run, replay, live, calibrate. |

**Fan model:**

- d(s)/dt = (u^p − s²)/τ, with τ = τ_up while spinning up and τ_down while spinning down. Thrust = T_full · s².
- Calibrated values in `params.json`: τ_up 0.5 s, τ_down 1 s, p 0.5, hover at motor throttle 0.065 (script 0.46), `inertia_scale` 6 (the point-mass model underestimates rotational inertia), rotational damping 9000, CoM shift x −0.05 m, ground_alt 16.765.
- Fit quality over 1-second predictions:
  - Height RMS 0.18 m, against 0.42 m for the baseline of continuing at the starting vertical speed.
  - Roll RMS 2.2° (baseline 3.3°), pitch RMS 2.9° (baseline 3.7°).

**Validation:** `sim_vs_game.png` overlays the simulator flying the real v1 and v2 scripts with the game logs.

- v1: the simulator reproduces the throttle bang-bang and the hopping period. The hops are about half as high as in the game.
- v2: the simulator reproduces the oscillation, but it **lifts off too early** (2 s instead of 9 s) and **does not flip**.

So the simulator is good for comparing controllers, but less stable than the game. Prefer controllers that are robust across the fan-model variants in `tune.py` (calibrated, slow, linear).

**Vehicle XML notes:**

- Components are `<c d="name">` elements with `<o r="..." sc=...>` and `<vp x y z>` (1 voxel = 0.25 m).
- `r` is the rotation matrix listed column by column: R = reshape(r,3,3).T.
- Logic links are in `<logic_node_links>`. Link type absent = bool, 1 = number, 4 = electric, 5 = composite.
- Lua scripts are stored in a `script` attribute **with raw newlines**. Escape them as `&#10;` before parsing with ElementTree, or the newlines are lost.
- When writing a script into the XML, avoid `"`, `<`, `>` and `&`. The Lua scripts here use single quotes for this reason.
- **Microcontroller blocks:**
  - Nodes: `mode="1"` = input; node type 0 bool, 1 number, 5 composite.
  - Bridge types: 0 bool in, 1 bool out, 2 number in, 3 number out, 4 composite in, 5 composite out.
  - Block types:
    - 10: function, with the expression in `e` and inputs x,y,z,w,a,b,c,d.
    - 11: clamp.
    - 15: constant `<n>`.
    - 31: composite read number, with a 0-based channel `i`.
    - 34: property number, with `n` = name and `<v>` = value.
    - 40: composite write number, with `count` and a 0-based `offset`.
    - 56: Lua, with the `script` attribute.
- **Making a vehicle copy with a new script** (how bird1_log_v2 was made):
  1. Copy the XML text.
  2. Replace the `script="..."` attribute of the Lua block, with newlines as `&#10;` or kept raw.
  3. Rename the microcontroller's `name="..."`.
  4. Optionally change property values.
  5. Save it under a new name and copy the `.png`.

## Telemetry

- `telemetry_server.py` listens on 127.0.0.1 and ::1, port 8765. `/log<suffix>?d=v1,v2,...` appends a row to `flight_log<suffix>.csv`.
- Columns: wall_time, tick, target_alt, alt, pos_x, pos_y, pos_z, roll, yaw, pitch, vel_x, vel_y, vel_z, rate_roll, rate_yaw, rate_pitch, throttle, pitch_corr, roll_corr, m1_x_plus, m2_z_plus, m3_x_minus, m4_z_minus.
- The scripts send one row every 6 ticks (10 Hz), with busy/timeout handling so that requests do not pile up.
- The game must be running on the same PC as the server.

## v3 controller (`copter_v3_template.lua`, tuned with `tune.py`)

- **Altitude is cascaded:** the height error becomes a wanted climb speed (KP_ALT, limited to VUP/VDN). That speed error drives the throttle (KP_VY) on top of HOVER. An integral (KI_VY) with anti-windup finds the true hover throttle. The throttle is divided by cos(tilt).
- **Attitude:** PD with the gyro converted to rad/s, plus an optional I term. The output is limited to ±ATT_MAX so that altitude control keeps some authority.
- **What the attitude sweep showed:** with the fan lag, the attitude loop needs strong rate damping. KD_ATT about 2–4 with KP_ATT about 0.8 is stable. KD 0.25 (similar to the old scripts' effective D) oscillates and flips.
- `tune.py` writes `tune_results.json` and prints the best gains. The test is lever 30 from the ground, then 25 at 30 s, then 32 at 45 s, in three fan models.

## Status (2026-12-12)

**Done:**

- The simulator, calibration, validation, 3D viewer and live mode.
- A gain search of 111 candidates in 3 fan models (`tune_results.json`). The best gains are in `copter_v3.lua`: HOVER 0.6, KP_ALT 0.3, VUP 1.5, VDN 1.5, KP_VY 0.25, KI_VY 0.02, KP_ATT 1.2, KD_ATT 3.0, KI_ATT 0, ATT_MAX 0.35.

  | fan model | altitude RMS | overshoot | max tilt |
  | --- | --- | --- | --- |
  | calibrated | 0.44 m | 0.9 m | 2° |
  | slow | 1.75 m | 1.5 m | 4° |
  | linear | 1.76 m | **6.7 m** | 25° |

  No flips in any model. The weak case is the linear model.
- `copter_v3.lua` has no `<`, `>`, `&` or `"` (comparisons go through a helper `lt(a,b)`), so it can sit inside the XML attribute.
- Created **`bird1_log_v3.xml`/`.png`** in the game's vehicle folder (a copy is in `vehicles\`). It is `bird1_log_v2` with the v3 script and the microcontroller renamed "Copter Brain v3 LOG". It logs to `/log_v3`, so the telemetry server writes `flight_log_v3.csv`.
- In the simulator, with lever 30, bird1_log_v3 climbs from the ground to 30 in about 10 s and holds within ±0.7 m, with at most 1.8° of tilt. It settles about 0.3 m low because KI_VY is small. See `replay_v3.html`.

**Not done yet / next:**

1. Have the user fly `bird1_log_v3` in the game:
   - Start `telemetry_server.py` first.
   - Set the throttle lever to about 30, because the default of 20 is only 1.4 m above the tarmac.
2. Compare the flight: `python -m stormsim replay --log flight_log_v3.csv --vehicle vehicles\bird1_log_v3.xml --with-sim --lever 30`.
3. Recalibrate with all three logs, then rerun `tune.py`. Consider narrowing the search space around the best gains, raising KI_VY a little to remove the offset, and penalising overshoot in the linear model.
4. If the game flight still oscillates in attitude, raise KD_ATT before KP_ATT. That is what the attitude sweep showed.
5. The simulator's known gaps:
   - It lifts off earlier than the game and is more stable than the game: the real v2 flipped, the simulated one did not.
   - The ground contact is crude.
   - There is no yaw torque from the fans and no wind.

**Files not in the archive:** `.venv` (recreate it with requirements.txt) and the scratch scripts.
