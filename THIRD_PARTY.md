# Third-party software

| component | where | licence |
| --- | --- | --- |
| Bullet Physics 3.25 (LinearMath, BulletCollision, BulletDynamics) | `crates/swb-bullet/bullet`, vendored | zlib (`crates/swb-bullet/bullet/LICENSE.txt`) |
| Lua 5.3 | built by the `mlua` crate (`vendored`) | MIT |
| `mlua`, `axum`, `tokio`, `serde`, `clap`, `ureq`, `rusqlite`, `glam` and the other crates in `Cargo.lock` | crates.io | MIT and/or Apache-2.0 (see each crate) |
| three.js | loaded from a CDN by the web UI (`crates/swb-server/web/index.html`) | MIT |
| SQLite | bundled by `rusqlite` | public domain |

The Windows build of `swb.exe` (see the Dockerfile) links the MinGW runtime statically.

Stormworks: Build and Rescue is the property of its owner; nothing from it is included here
(see the README).
