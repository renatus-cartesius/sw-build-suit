#!/usr/bin/env bash
# Development launcher: prepares out/gamehost/work from the installed game and runs server64.exe
# under Wine with the swb-gamehost agent in place of steam_api64.dll and the harness addon
# (addon/) loaded. Nothing from the game is copied into the repository: the work folder lives
# under out/ (ignored by git). `swb test --engine game` does the same preparation itself.
#
#   crates/swb-gamehost/dev-run.sh [seconds]     # default: run until killed
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
GAME="${STORMWORKS_DIR:-$HOME/.local/share/Steam/steamapps/common/Stormworks}"
OUT="$ROOT/out/gamehost"
WORK="$OUT/work"
export WINEPREFIX="$OUT/prefix"
export WINEDEBUG="${WINEDEBUG:--all}"

make -s -C "$ROOT/crates/swb-gamehost/dll" OUT="$OUT"

mkdir -p "$WORK"
for f in server64.exe steamclient64.dll tier0_s64.dll vstdlib_s64.dll steam_appid.txt; do
    cp -u "$GAME/$f" "$WORK/$f"
done
cp -u "$GAME/steam_api64.dll" "$WORK/steam_api64_real.dll"
cp "$OUT/steam_api64.dll" "$WORK/steam_api64.dll"
ln -sfn "$GAME/rom" "$WORK/rom"

if [ ! -d "$WINEPREFIX/drive_c" ]; then
    wineboot -i >/dev/null 2>&1
fi
APPDATA_DIR="$WINEPREFIX/drive_c/users/$USER/AppData/Roaming/Stormworks"
mkdir -p "$APPDATA_DIR"
if [ ! -f "$APPDATA_DIR/server_config.xml" ]; then
    cat > "$APPDATA_DIR/server_config.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<server_data port="25564" name="swb-gamehost" seed="1" save_name="swb_gamehost" max_players="1" password="swb" base_island="data/tiles/island12.xml" infinite_resources="true" infinite_batteries="false" infinite_fuel="false" vehicle_damage="false" player_damage="false" npc_damage="false" lightning="false" override_weather="true" override_time="true" override_wind="true" wildlife_enabled="false" unlock_components="true">
	<admins/>
	<authorized/>
	<blacklist/>
	<whitelist/>
	<playlists>
		<path path="data/missions/swb_harness"/>
	</playlists>
	<mods/>
</server_data>
EOF
fi

mkdir -p "$APPDATA_DIR/data/vehicles" "$APPDATA_DIR/data/missions/swb_harness"
cp "$ROOT/crates/swb-gamehost/addon/"{playlist.xml,script.lua} "$APPDATA_DIR/data/missions/swb_harness/"

cd "$WORK"
if [ -n "${1:-}" ]; then
    exec timeout "$1" wine server64.exe
else
    exec wine server64.exe
fi
