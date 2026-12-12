# Part catalog

`catalog.json` is generated from the game's part definitions and is not committed.
Build it from your own Stormworks install:

```sh
swb catalog import "<Stormworks install dir>"      # 759 parts + world constants
swb catalog learn "<Stormworks install dir>/rom/data" vehicles   # editor properties from saved vehicles
```
