# Plan: projects, editing and simulation service

Goal: the server becomes the hub. It holds **projects** (vehicles, microcontrollers, Lua,
imported game files), builds them incrementally, and runs simulations through a **simulation
service**. The **web UI** and the **CLI** are clients of the same API: SWBL and Lua files are
edited in the web UI and uploaded (synced) from the CLI.

```
 web UI (editor, 3D, signals) ─┐                     ┌─ project store (files on disk + index)
                               ├─ HTTP + WebSocket ─ server ─ build service (incremental compile, diagnostics)
 CLI (push/pull/watch, build) ─┘                     └─ simulation service (sessions, batch runs)
```

## 1. Projects

A project is a directory, so it works with git, editors and the CLI alike:

```
my-copters/
  swb.toml            manifest: name, targets, defaults (ground, water, params), scenarios
  src/                *.swbl (vehicles), *.swmc (microcontrollers)
  lua/                *.lua (scripts referenced with `lua file "..."`)
  import/             game XML brought in (vehicles, microcontrollers)
  scenarios/          simulation tests (phase 4 of DESIGN.md)
  .swb/               server-owned: index, build cache, run history (not synced, gitignored)
```

```toml
# swb.toml
name = "my-copters"
[targets.quad]        # one entry per vehicle/microcontroller to build
source = "src/quad.swbl"
[sim]
ground = 16.765
```

The server keeps one **workspace** directory (`swb serve --workspace ./projects`), one
subdirectory per project.

### Efficient organisation

- **Files on disk are the source of truth**; the server adds an index in `.swb/index.json`:
  per file its sha-256, size, kind and revision; per project a monotonically increasing
  revision number.
- **Dependency graph** from parsing: `import` lines and `lua file` references. A change to
  `lua/brain.lua` marks exactly the microcontrollers and vehicles that use it as dirty.
- **Incremental build cache** in `.swb/cache/`: compiled outputs keyed by the hash of all their
  inputs plus the catalog version; unchanged targets are never recompiled. Parse results (ASTs)
  are cached per file hash in memory.
- **Optimistic concurrency**: every file has an ETag (its sha-256). Writes carry `If-Match`; a
  stale write gets `409 Conflict` with both versions, so web UI and CLI edits never silently
  overwrite each other.
- **Watching**: the server watches the workspace (`notify` crate), so edits made directly on
  disk (an editor, `git pull`) show up in the web UI and trigger rebuilds just like API writes.
- **Catalog** loaded once and shared; its version (hash) is part of every cache key.

## 2. API additions (v1)

Projects and files:

```
GET    /api/projects                                  list
POST   /api/projects                {name, template?}  create (template: empty, quadcopter, boat)
GET    /api/projects/{p}                              manifest, revision, targets, status
DELETE /api/projects/{p}
GET    /api/projects/{p}/files                        tree: path, kind, size, sha256, revision
GET    /api/projects/{p}/files/{path}                 content (ETag)
PUT    /api/projects/{p}/files/{path}                 write (If-Match); returns new ETag + diagnostics
DELETE /api/projects/{p}/files/{path}                 (If-Match)
POST   /api/projects/{p}/files/{path}/move            {to}
POST   /api/projects/{p}/sync           {files: {path: sha256}}  -> {upload: [...], download: [...], conflicts: [...]}
PUT    /api/projects/{p}/blobs/{sha256}               upload content for sync (gzip)
GET    /api/projects/{p}/archive                      .tar.gz of the project
```

Build and editor support:

```
POST /api/projects/{p}/check     {path, content}      diagnostics for an unsaved buffer (no write)
POST /api/projects/{p}/build     {targets?}           -> {build, diagnostics, artifacts}
GET  /api/projects/{p}/builds/{b}/artifacts/{name}    game XML (vehicle / microcontroller)
GET  /api/projects/{p}/builds/{b}/geometry/{target}   voxels for a 3D preview without simulating
POST /api/projects/{p}/complete  {path, content, offset}  part ids, node names, properties, ports
POST /api/projects/{p}/hover     {path, content, offset}  part/node/property docs from the catalog
POST /api/projects/{p}/definition {path, content, offset} imports, names, Lua files
GET  /api/catalog/search?q=      GET /api/catalog/parts/{id}
```

Simulation (sessions belong to projects and are built from a revision):

```
POST /api/projects/{p}/sessions  {target, revision?, config?, hot_reload?}  -> session (existing session API)
POST /api/projects/{p}/runs      {scenario | target, seconds, controls}     batch job -> run id
GET  /api/projects/{p}/runs/{r}                                             status, results, CSV, recording
```

Events (one WebSocket per project): `/api/projects/{p}/events` pushes `file_changed`,
`build_started/finished` (with diagnostics), `session_started/stopped`, `run_finished`.

Errors are JSON `{error, code, details}`; diagnostics are `{path, line, col, end, severity, message}`
(the existing compiler diagnostics already carry spans).

## 3. Simulation service

- A `SimBackend` interface: create a session from a compiled `Vehicle` + `SimConfig`, send
  commands, subscribe to frames, run headless jobs.
- **In-process backend** first (today's per-session threads, moved behind the interface).
- **Worker backend** next: `swb sim-worker` processes connected over a local socket with the
  same JSON messages. Isolates crashes and runaway scripts, uses all cores for batch runs, and
  can run on other machines later.
- **Hot reload**: when a session's sources change, the service rebuilds and either swaps the Lua
  script in place (scripts only) or restarts the session at t=0 (structure changed), and tells
  the UI which.
- **Recordings**: sessions and runs can record frames and signals (`.swb/runs/<id>/`), for
  replay in the UI and comparison with in-game flight logs (calibration).
- **Frames over binary WebSocket messages** (packed `Float32Array` poses; signals as deltas) once
  vehicles get large; JSON stays available for debugging.

## 4. Web UI

One page, four areas:

- **Explorer** (left): projects, file tree with kinds and build status, create/rename/delete,
  drag-and-drop upload of game XML and Lua files.
- **Editor** (centre): Monaco (pinned version from a CDN), tabs; SWBL syntax highlighting
  (Monarch grammar) and Lua; diagnostics as you type (debounced `/check`); completion of part
  ids, node names (`motor[i].` lists the motor's nodes), properties and ports; hover with part
  size, mass and nodes; go to definition; save with ETag and a conflict view (theirs/mine).
- **Run** (right): the existing 3D view and controls, opened on the current target with
  **Build & Run**; hot reload on save; a geometry-only preview when not simulating.
- **Panels** (bottom): diagnostics, build output, signals/plots, runs history, script logs.

Rendering stays cheap (as now): Lambert materials, no shadows, instanced voxels.

## 5. CLI

The current local commands stay (offline use). New remote commands:

```
swb remote add home http://127.0.0.1:8770 [--token ...]   (~/.config/swb/config.toml)
swb init [--template quadcopter]       create a project directory with swb.toml
swb push [dir]                         hash-based sync up (only changed files)
swb pull [dir]                         sync down
swb watch [dir]                        push on every save, print diagnostics as they arrive
swb build --remote [target]            build on the server, print diagnostics
swb sim --remote target -s 30 ...      run a job on the simulation service, fetch CSV
swb sessions / swb session open|stop   manage live sessions (and print the web UI link)
swb export target                      download built XML into the game's vehicles folder
```

`swb export` runs on the player's machine, so it can write into
`%APPDATA%\Stormworks\data\vehicles` even when the server is remote.

## 6. Security

- Binds to 127.0.0.1 by default; `--host 0.0.0.0` requires `--token` (bearer token).
- Paths are normalised and confined to the project (no `..`, no absolute paths, no symlinks
  out); per-file and per-request size limits.
- Lua already runs sandboxed with an instruction budget; workers add process isolation.

## 7. Milestones

| # | milestone | done when |
| --- | --- | --- |
| 1 | Project store + file API | projects and files CRUD with ETags and conflicts; index and dependency graph; workspace watcher; API tests |
| 2 | CLI sync | `swb init/push/pull/watch` with hash-based sync; round trip CLI → server → CLI is byte-identical |
| 3 | Build service | incremental builds with cache; `/check` and `/build` diagnostics; artifacts; `swb build --remote`, `swb export` |
| 4 | Web editor | explorer + Monaco + SWBL grammar + live diagnostics + save/conflicts |
| 5 | Project sessions | Build & Run from the editor; hot reload of Lua and SWBL; events WebSocket |
| 6 | Editor intelligence | completion, hover, definition (the same engine can back a VS Code language server later) |
| 7 | Simulation workers + runs | `SimBackend` with worker processes, batch run queue, recordings, replay in the UI; feeds the scenario test framework |

Milestones 1–3 need no UI work and give the CLI workflow end to end; 4–5 give the web workflow;
6–7 are quality and scale.

## Open questions

1. Single user on one machine, or a shared server for several people (accounts, permissions)?
2. Should the server commit project revisions to git automatically, or leave git to the user?
3. Monaco from a CDN (as three.js is now), or bundled for offline use?
4. Is the server ever remote from the game machine (affects `swb export` and file paths)?
