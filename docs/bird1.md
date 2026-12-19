# bird1: facts from in-game flights

bird1 is the quadcopter this suite was first built to debug. Copies of the vehicle are in
`vehicles/` (`bird1.xml` is the original; `bird1_log*.xml` add telemetry logging).

## Vehicle

- 239 components, mass 2299 (definitions: block 1, fan_large 10, motor_medium 100,
  battery_large 800, seat 24).
- Four `fan_large` (thrust +y), each driven by a `motor_medium` whose RPS node touches the fan's.
- "Copter Brain" microcontroller: Lua outputs m1..m4, each × 0.14 and clamped 0..1 to the
  motors. m1 → +x fan, m2 → +z, m3 → −x, m4 → −z. Inputs: physics sensor composite on channels
  1–14; ch18 = target altitude (throttle lever 0–300), ch19 = altimeter, ch20–23 = properties.

## Verified from logs

- Physics sensor composite: ch1–3 position (x east, y up, z north); ch4–6 Euler angles in
  radians (roll ch4 > 0 lowers the +z side, ch5 yaw, pitch ch6 > 0 raises the +x side); ch7–9
  velocity in the body frame; ch10–12 angular rates in **revolutions per second** (ch10 and ch12
  are not body rates: they turn with the heading, see `openspec/specs/game-facts`); ch13 speed;
  ch14 angular speed; ch15/16 direct local Z/X tilt and ch17 compass in turns. Prefer the direct
  tilt channels for attitude control: the Euler angles can switch between valid ±π branches.
- The original scripts treated the gyro as rad/s, so their D term was ~6× too weak (v3 fixes it).
- O'Neill Airbase tarmac is 16.765 m above sea level; the altimeter reads 18.64 on the ground,
  so a target of 20 is only ~1.4 m up. Simulate with `--ground 16.765`.
- v1 hopped 0–2.3 m with bang-bang throttle (~2 s cycle). v2 sat 9 s on the ground, rose 3.8 m,
  oscillated with growing tilt and flipped at ~36–42 s.
- Fans spool slowly: spin-up ~0.5–2 s, spin-down ~1–2 s. Hover at motor throttle ~0.065.
- Rotational inertia: a point-mass fit needed ~6×; Bullet's compound inertia gives 4.9–5.5×
  for bird1, so the game uses compound inertia (see DESIGN.md).

## Logging flights

`tools/telemetry_server.py` listens on port 8765; a script calling
`async.httpGet(8765, '/log<suffix>?d=v1,v2,...')` appends rows to `flight_log<suffix>.csv`
(columns in the server). `tools/copter_logging_v2.lua` is the logging controller used for v2.
