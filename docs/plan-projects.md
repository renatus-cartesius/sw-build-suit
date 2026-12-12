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

## Decisions

- **Single user.** No accounts, roles or logins. The server binds to 127.0.0.1 by default; an
  optional token is only for exposing it on a network.
- **History in a database.** Projects live in one SQLite database (`workspace.db`): files are
  content-addressed blobs, and every change is an internal commit (revision) with a parent, a
  time, a message and its source (web, cli, server). History, diff and restore come for free.
- **Not coupled to host paths.** The server is a separate platform: nothing reads or writes the
  user's disk. Files go in and out as **archives** (zip and tar.gz; RAR cannot be written with
  open tools, zip opens everywhere including Windows): project import/export, and build exports
  laid out like the game's `data/` folder (`vehicles/*.xml`, `microprocessors/*.xml`) to unpack
  into it.
- **Monaco from a CDN** for now; bundling for offline use is in the backlog.

## 1. Projects

A project is a tree of files inside the store, laid out by convention:

```
swb.toml            manifest: name, targets, defaults (ground, water, params), scenarios
src/                *.swbl (vehicles), *.swmc (microcontrollers)
lua/                *.lua (scripts referenced with `lua file "..."`)
import/             game XML brought in (vehicles, microcontrollers)
scenarios/          simulation tests (phase 4 of DESIGN.md)
```

```toml
# swb.toml
name = "my-copters"
[targets.quad]        # one entry per vehicle/microcontroller to build
source = "src/quad.swbl"
[sim]
ground = 16.765
```

### Storage (SQLite)

```
projects  (id, name unique, head revision, created)
blobs     (sha256 primary key, size, data)                 content-addressed, shared by all projects
revisions (id, project, parent, time, message, source)     one per commit
entries   (revision, path, sha256)                         the full tree of each revision
```

Unchanged files cost one row per revision and no copies, since blobs are shared. Every write
(web save, CLI push, archive import) is one revision.

### Efficient organisation

- **Dependency graph** from parsing: `import` lines and `lua file` references. A change to
  `lua/brain.lua` marks exactly the microcontrollers and vehicles that use it as dirty.
- **Incremental build cache** (milestone 3): compiled outputs keyed by the hash of all their
  inputs plus the catalog version; unchanged targets are never recompiled. Parse results are
  cached per blob hash.
- **Optimistic concurrency**: every file read returns its sha-256 (ETag); writes carry the
  sha-256 they were based on (`If-Match`). A stale write gets `409 Conflict` with both versions,
  so web UI and CLI edits never silently overwrite each other.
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
GET    /api/projects/{p}/history?limit=                revisions, newest first
GET    /api/projects/{p}/revisions/{r}                changed paths vs. its parent
POST   /api/projects/{p}/restore        {revision}    new revision with that tree
GET    /api/projects/{p}/archive?format=zip|tar.gz&revision=   download the project
POST   /api/projects/{p}/archive                      upload zip/tar.gz: one revision with its files
GET    /api/projects/{p}/builds/{b}/export?format=zip|tar.gz   game-ready vehicles/ + microprocessors/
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
swb export target -o build.zip         download built XML as an archive (vehicles/, microprocessors/)
swb project export|import              whole project as zip/tar.gz
```

The server never touches the player's folders; the player unpacks the export archive into
`%APPDATA%\Stormworks\data` (or `swb export --unpack <dir>` does it locally).

## 6. Security

- Binds to 127.0.0.1 by default; `--host 0.0.0.0` asks for a `--token` (bearer token).
- Paths are validated (relative, no `..`, no absolute paths, limited character set) and only
  exist inside the store; per-file and per-request size limits; archive entries are validated
  the same way.
- Lua already runs sandboxed with an instruction budget; workers add process isolation.

## 7. Milestones

Done: **1** (`crates/swb-store`, `crates/swb-server/src/projects.rs`) and **2** (`swb init`,
`push`, `pull`, `watch`, `project list|create|delete|files|history|restore|export|import`;
`crates/swb-cli/src/remote.rs`). The CLI keeps `.swb/state.json` (file versions at the last
sync), so neither side overwrites the other's unsynced edits; conflicts land in `<file>.server`.

| # | milestone | done when |
| --- | --- | --- |
| 1 ✅ | Project store + file API | projects and files CRUD with ETags and conflicts; index and dependency graph; workspace watcher; API tests |
| 2 ✅ | CLI sync | `swb init/push/pull/watch` with hash-based sync; round trip CLI → server → CLI is byte-identical |
| 3 ✅ | Build service | incremental builds with cache; `/check` and `/build` diagnostics; artifacts; `swb build --remote`, `swb export` |
| 4 | Web editor | explorer + Monaco + SWBL grammar + live diagnostics + save/conflicts |
| 5 | Project sessions | Build & Run from the editor; hot reload of Lua and SWBL; events WebSocket |
| 6 | Editor intelligence | completion, hover, definition (the same engine can back a VS Code language server later) |
| 7 | Simulation workers + runs | `SimBackend` with worker processes, batch run queue, recordings, replay in the UI; feeds the scenario test framework |

Done in 3, beyond the table: the web UI's Project panel (menu: new, rename, duplicate, import,
download, delete; build, run, files, history with restore, builds) and sessions started from
project builds (`POST /api/sessions {project, vehicle}`; sim settings from `swb.toml`), which is
the first half of milestone 5.

Milestones 1–3 need no UI work and give the CLI workflow end to end; 4–5 give the web workflow;
6–7 are quality and scale.

## Backlog

- Bundle Monaco and three.js for offline use.
- VS Code language server on top of the editor-intelligence endpoints.
