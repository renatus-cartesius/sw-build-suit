# Sea Chart addon

A Stormworks addon that plans routes for boats over the whole sea, on any seed. It knows every
tile type's coastline (land and the shallowest water band, from the game's own map geometry)
and asks the game which tile lies where. The Rescue Boat uses it through its `Link` chip; without
the addon the boat falls back to its built-in chart of Isle of Donkk on seed 5103.

## Install

1. `swb install rescue_boat` on the game PC puts the addon in the game's
   `data/missions/sea_chart/` with the boat. (By hand: copy `playlist.xml` and `script.lua` to
   `%APPDATA%\Stormworks\data\missions\sea_chart\`.)
2. Start a **new** save and tick "Sea Chart" under enabled addons. (Addons are chosen when a save
   is created.) On a dedicated server, add `<path path="data/missions/sea_chart"/>` to the
   `<playlists>` in `server_config.xml`.
3. Spawn the Rescue Boat. Type `?seachart` in chat to see the boats the addon serves.

## What it does

- A boat takes part when it has the dials "SC goal x", "SC goal y", "SC request" and the keypad
  "SC value". When "SC request" changes, the addon plans from the boat's position to the goal on
  the dials and streams the answer into the keypad (details in `tools/sea_chart_link.lua`).
- Routes keep at least 50 m from land and the shallowest water band, on a 100 m grid. Up to two
  routes: B passes the land in the way on the other side of A, and is dropped when more than
  twice as long. A berth or a goal by a quay connects to the nearest charted water within 400 m.
- No route: the goal is ashore, in water cut off from the boat (railway trestles count as walls,
  as in the game's own ocean pathfinding), or more than about 400 000 cells of search away.
- The chart knows the coast, not other vessels, buoys or wrecks.

## Build

`script.lua` is generated; do not edit it.

```
python3 tools/world_masks.py   # tile masks from the game install -> out/world_masks.json
python3 tools/build_addon.py   # tools/sea_chart.lua + tools/sea_chart_link.lua + masks -> addon/
lua tools/test_sea_link.lua    # addon and Link chip together, on a mock of seed 5103
```

The masks are derived from the game's map geometry at 50 m; no game file is copied.
