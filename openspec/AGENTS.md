# OpenSpec instructions

This folder is the project's specification in the [OpenSpec](https://github.com/Fission-AI/OpenSpec)
layout. It records **what the suite must do and the facts it rests on**, so that a person or an AI
assistant can pick the work up without the conversation that produced it.

- `project.md`: purpose, stack, conventions, constraints, and where everything lives.
- `specs/<capability>/spec.md`: the current behaviour, as requirements with scenarios.
  `game-facts` holds what was verified in the game itself (flight logs, decompiled presets): read
  it before changing a sensor, a sign convention or a calibration.
- `changes/<id>/`: proposed changes (`proposal.md`, `tasks.md`, spec deltas). Finished changes
  move to `changes/archive/<date>-<id>/`.

Rules for keeping it true:

1. A change that alters behaviour updates the matching `spec.md` in the same commit.
2. A fact learned in the game (a sign, a unit, a lag, a part quirk) goes into
   `specs/game-facts/spec.md` with its source (log, preset, test), even if a README says it too.
3. Requirements use SHALL/MUST; every requirement has at least one `#### Scenario:` with
   WHEN/THEN lines. Point at the test that checks it when there is one.
4. Write in English, like every file in the repository.
