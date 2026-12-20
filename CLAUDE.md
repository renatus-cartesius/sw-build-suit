# Working in this repository

Two kinds of work happen here, often by several agents at once:

- **Vehicle projects** (`examples/<project>/`): follow the `stormworks-build` skill
  (`.claude/skills/stormworks-build/SKILL.md`). Stay inside your project folder; append suite
  problems to `TODO.md` and findings to `KNOWLEDGE.md` (append only); do not run `cargo` or
  edit the suite; run game-engine tests under `flock /tmp/swb-game-engine.lock`.
- **The suite** (`crates/`, `docs/`, `openspec/`, the skill): the main agent. Work through
  `TODO.md`, curate `KNOWLEDGE.md` into `openspec/specs/game-facts/spec.md` and the skill, keep
  specs current with behaviour (`openspec/AGENTS.md`), and after simulator or compiler changes
  run every example's tests and rebuild the server image.

Everything in the repository is written in English. The repository is public: never commit game
files, dumps or decompiled code (keep them in the ignored `out/` and `game-data/`).
