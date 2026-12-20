# KNOWLEDGE: findings from vehicle work

Agents append what they learn while building and testing vehicles: facts about the game and its
parts, measurements, experiment results, approaches that failed and why, process pitfalls. The
main agent checks each entry and moves verified facts into `openspec/specs/game-facts/spec.md`
or the `stormworks-build` skill, then marks it "Curated". Read the curated sources first; this
file holds what is newer.

Append only, in English, one entry per finding:

```
## <date> · <project> · <one-line finding>
- Fact: what is true, with numbers.
- Source: test and engine, CSV, flight log or in-game trial.
- Confidence: verified in game | simulator only | hypothesis.
- Use: what to do with it when building a vehicle.
```

## Entries

## 2026-12-20 · cargo_steady · lift stiffness limit
- Fact: Cargo Steady's lift loop oscillates vertically with "Lift P" 0.15 and above (hover
  height swings 3 m, propeller pitch 0.27-0.99) on the simulator; P 0.05, D 0.01, I 0.01 is calm
  (±0.4 m). Reading the vertical speed from the height change instead of the sensor did not help.
- Source: simulator sweeps of test 99 (diag hover) and 27.
- Confidence: simulator only.
- Use: start lift loops soft; the propeller thrust responds with pitch² and shaft speed.

## 2026-12-20 · cargo_steady · first ticks of a chip see the vehicle as airborne
- Fact: on the first tick after spawn the flight chip has not yet seen "landed", so a mixer that
  runs the propellers unless landed spins them at spawn; and the spawn drop changes the height
  the chip remembers as ground.
- Source: simulator, test 01; the fix passes test 01 and 08 on the game engine too.
- Confidence: simulator only (the fix is verified in game).
- Use: run the propellers only when lift is commanded (> 0), and take the ground height during
  the first half second as well as while landed.
