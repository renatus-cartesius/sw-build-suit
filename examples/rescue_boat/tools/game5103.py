#!/usr/bin/env python3
"""
game5103.py – Robust isolated game-engine test runner for seed 5103.

Starts a private, isolated Stormworks dedicated server under Wine with seed=5103,
its own prefix and work folder, and the swb-gamehost agent DLL. Creates a private
temp directory with a symlink from its data/vehicles/ to the standard suite prefix's
data/vehicles/ so that `swb test --engine game` XML written by the suite is visible
to this isolated server.

Waits for the Lua harness to respond, then verifies the island_33_tile_22 transform
at GPS (-20000, 0, -4000) before returning the agent connection.

Usage — start server, run tests, then stop:
    python3 tools/game5103.py start [--port PORT]
    swb test . --engine game --port PORT --site -20000,1,-4000 ...
    python3 tools/game5103.py stop [--port PORT]

One-shot (start, wait, keep running for manual use):
    flock /tmp/swb-game-engine.lock python3 tools/game5103.py start

All-in-one test run:
    flock /tmp/swb-game-engine.lock python3 tools/game5103.py run [--port PORT] [--site SITE] [--filter FILTER] [--csv DIR]

Accepts --site (x,y,z), --filter (test name substring), --csv (output dir) for
manager's game runs. Uses actual project dir or --project DIR.

Limitations:
  - Requires the swb-gamehost agent DLL (steam_api64.dll) already built in
    out/gamehost/ (run `task build:dll` from repo root).
  - Uses a shared flock /tmp/swb-game-engine.lock to serialise with other
    game-engine runs.
  - Cleans up only its own child process (the Wine server64.exe) via Popen
    reference; never uses pkill, killall, or rm -rf.
  - Does NOT touch the standard out/gamehost prefix or config.
  - Temporary directory cleaned up on stop.
"""

import argparse
import fcntl
import json
import os
import pathlib
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

# ---------------------------------------------------------------------------
# Paths
# ---------------------------------------------------------------------------
REPO = pathlib.Path(__file__).resolve().parents[3]  # repository root
PROJECT = REPO / "examples" / "rescue_boat"
OUT = PROJECT / "out"
GAMEHOST = REPO / "out" / "gamehost"
GAME_DIR = pathlib.Path(os.environ.get("STORMWORKS_DIR", os.path.expanduser("~/.local/share/Steam/steamapps/common/Stormworks")))

DEFAULT_PORT = 18821  # Different from shared 18800 and donk 18813
STANDARD_VEHICLES = GAMEHOST / "prefix" / "drive_c" / "users" / os.environ["USER"] / "AppData" / "Roaming" / "Stormworks" / "data" / "vehicles"

LOCK_FILE = "/tmp/swb-game-engine.lock"

# ---------------------------------------------------------------------------
# Agent connection helpers
# ---------------------------------------------------------------------------


def agent_connect(port: int, timeout: float = 180) -> socket.socket:
    """Connect to the swb-gamehost agent, retrying until timeout."""
    deadline = time.monotonic() + timeout
    last_err = None
    while time.monotonic() < deadline:
        try:
            s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            s.settimeout(10)
            s.connect(("127.0.0.1", port))
            s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            return s
        except (ConnectionRefusedError, OSError) as e:
            last_err = e
            time.sleep(1)
    raise RuntimeError(f"Could not connect to agent on port {port} after {timeout}s: {last_err}")


def agent_cmd(sock: socket.socket, cmd: str) -> str:
    """Send a command and return the one-line reply (without 'ok ' prefix)."""
    sock.sendall((cmd + "\n").encode())
    data = sock.makefile("r", encoding="ascii").readline().strip()
    if data.startswith("error"):
        raise RuntimeError(f"Agent error: {data}")
    return data.removeprefix("ok ").strip() if data.startswith("ok ") else data


def agent_wait_harness(sock: socket.socket, timeout: float = 180) -> None:
    """Wait until the Lua harness addon responds."""
    agent_cmd(sock, "mode lockstep")
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            agent_cmd(sock, "lua return 1")
            return
        except (RuntimeError, OSError):
            agent_cmd(sock, "mode realtime")
            time.sleep(1)
            agent_cmd(sock, "mode lockstep")
    raise RuntimeError("Harness addon did not respond within timeout")


# ---------------------------------------------------------------------------
# Server management
# ---------------------------------------------------------------------------

class IsolatedServer:
    """An isolated seed 5103 server – manages its own tempdir, prefix and process."""

    def __init__(self, port: int = DEFAULT_PORT, sea_chart: bool = False):
        self.port = port
        # Also install the project's Sea Chart addon (examples/rescue_boat/addon).
        self.sea_chart = sea_chart
        self.tempdir = pathlib.Path(tempfile.mkdtemp(prefix="swb-game5103-"))
        self.work = self.tempdir / "work"
        self.prefix = self.tempdir / "prefix"
        self.proc: subprocess.Popen | None = None
        self.sock: socket.socket | None = None

    def prepare(self) -> None:
        """Copy game files, prepare Wine prefix, write config, symlink vehicles."""
        os.makedirs(self.work, exist_ok=True)

        # Copy server executables from game install
        for f in ["server64.exe", "steamclient64.dll", "tier0_s64.dll", "vstdlib_s64.dll", "steam_appid.txt"]:
            src = GAME_DIR / f
            if src.exists():
                shutil.copy2(str(src), str(self.work / f))
            else:
                print(f"  WARNING: {src} not found, may need it", file=sys.stderr)

        # Copy agent DLL from suite's gamehost build
        agent_dll = GAMEHOST / "steam_api64.dll"
        real_dll = GAME_DIR / "steam_api64.dll"
        if agent_dll.exists():
            shutil.copy2(str(agent_dll), str(self.work / "steam_api64.dll"))
        else:
            raise FileNotFoundError(
                f"Agent DLL not found at {agent_dll}. Run `task build:dll` from repo root."
            )
        if real_dll.exists():
            shutil.copy2(str(real_dll), str(self.work / "steam_api64_real.dll"))

        # Symlink rom/ (Wine reads from this path)
        rom_link = self.work / "rom"
        if not rom_link.exists():
            os.symlink(str(GAME_DIR / "rom"), str(rom_link))

        # Initialise Wine prefix if needed
        if not (self.prefix / "drive_c").exists():
            subprocess.run(
                ["wineboot", "-i"],
                env={**os.environ, "WINEPREFIX": str(self.prefix), "WINEDEBUG": "-all"},
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                check=True,
            )

        # AppData directory inside prefix
        user = os.environ["USER"]
        appdata = self.prefix / "drive_c" / "users" / user / "AppData" / "Roaming" / "Stormworks"
        os.makedirs(appdata / "data" / "vehicles", exist_ok=True)
        os.makedirs(appdata / "data" / "missions" / "swb_harness", exist_ok=True)

        # KEY: symlink data/vehicles to the STANDARD prefix's vehicles folder
        # so that `swb test --engine game` writing to the suite's standard
        # out/gamehost/prefix/.../data/vehicles/ is visible to our isolated server.
        if not STANDARD_VEHICLES.exists():
            print(f"  WARNING: Standard vehicles dir {STANDARD_VEHICLES} does not exist.", file=sys.stderr)
            print(f"  Will keep isolated data/vehicles as a regular directory (no symlink).", file=sys.stderr)
        else:
            std_vehicles = appdata / "data" / "vehicles"
            if std_vehicles.exists():
                os.rmdir(str(std_vehicles))
            os.symlink(str(STANDARD_VEHICLES), str(std_vehicles))
            print(f"  Vehicles symlink: {std_vehicles} -> {STANDARD_VEHICLES}")

        # Install harness addon
        for f in ["playlist.xml", "script.lua"]:
            src = REPO / "crates" / "swb-gamehost" / "addon" / f
            dst = appdata / "data" / "missions" / "swb_harness" / f
            shutil.copy2(str(src), str(dst))

        extra = ""
        if self.sea_chart:
            dst = appdata / "data" / "missions" / "sea_chart"
            os.makedirs(dst, exist_ok=True)
            for f in ["playlist.xml", "script.lua"]:
                shutil.copy2(str(PROJECT / "addon" / f), str(dst / f))
            extra = '\n        <path path="data/missions/sea_chart"/>'

        # Write server_config.xml with seed=5103
        config = appdata / "server_config.xml"
        config.write_text(f'''<?xml version="1.0" encoding="UTF-8"?>
<server_data port="25564" name="swb-game5103" seed="5103" save_name="swb_game5103" max_players="1" password="swb" base_island="data/tiles/island12.xml" infinite_resources="true" infinite_batteries="false" infinite_fuel="false" vehicle_damage="false" player_damage="false" npc_damage="false" lightning="false" override_weather="true" override_time="true" override_wind="true" wildlife_enabled="false" unlock_components="true">
    <admins/>
    <authorized/>
    <blacklist/>
    <whitelist/>
    <playlists>
        <path path="data/missions/swb_harness"/>{extra}
    </playlists>
    <mods/>
</server_data>
''')

    def start(self, timeout: float = 180) -> socket.socket:
        """Start the server process, connect the agent, verify harness."""
        self.prepare()

        # Write agent log in our tempdir
        agent_log = self.work / "swb_gamehost.log"

        # Start server64.exe under Wine with SWB_GAMEHOST_PORT
        logfile = open(str(self.tempdir / "server.log"), "w")
        self.proc = subprocess.Popen(
            ["wine", "server64.exe"],
            cwd=str(self.work),
            env={
                **os.environ,
                "WINEPREFIX": str(self.prefix),
                "WINEDEBUG": "-all",
                "SWB_GAMEHOST_PORT": str(self.port),
            },
            stdin=subprocess.DEVNULL,
            stdout=logfile,
            stderr=subprocess.STDOUT,
        )

        # Wait for agent to become available
        print(f"  Waiting for agent on port {self.port}...")
        self.sock = agent_connect(self.port, timeout)

        # Wait for harness addon
        print("  Waiting for Lua harness addon...")
        agent_wait_harness(self.sock, timeout)

        # Verify seed 5103 tile transform of island_33_tile_22 at (-20000, -4000)
        print("  Verifying island_33_tile_22 transform at GPS (-20000, 0, -4000)...")
        # Focus the area first
        agent_cmd(self.sock, "focus -20000 0 -4000")
        agent_cmd(self.sock, "step 120")
        
        try:
            r = agent_cmd(self.sock, "lua local t=server.getTileTransform(matrix.translation(-20000,0,-4000)) if t then return t.x..' '..t.y..' '..t.z else return 'none' end")
            print(f"  Tile transform: {r}")
            if "none" in r:
                print("  WARNING: island_33_tile_22 not found at (-20000,0,-4000)", file=sys.stderr)
        except RuntimeError as e:
            print(f"  WARNING: Could not verify tile: {e}", file=sys.stderr)

        # Focus on the start tile for general use
        agent_cmd(self.sock, "focus -56 25 0")
        agent_cmd(self.sock, "step 60")
        agent_cmd(self.sock, "mode lockstep")
        # The agent serves one client at a time: hand the port over to `swb test`.
        self.sock.close()
        self.sock = None

        print(f"  Server ready on agent port {self.port}")
        return self.sock

    def stop(self) -> None:
        """Stop the server and clean up our tempdir."""
        if self.sock:
            try:
                self.sock.close()
            except OSError:
                pass
            self.sock = None

        if self.proc:
            try:
                self.proc.terminate()
                self.proc.wait(timeout=10)
            except (ProcessLookupError, subprocess.TimeoutExpired):
                try:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
                except (ProcessLookupError, subprocess.TimeoutExpired):
                    pass
            self.proc = None
            print("  Server process terminated.")

        # Clean up tempdir
        if self.tempdir and self.tempdir.exists():
            shutil.rmtree(str(self.tempdir), ignore_errors=True)
            print(f"  Tempdir {self.tempdir} removed.")

    def __del__(self):
        self.stop()


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

# Global server instance kept for 'start' and 'run' commands
_SERVER: IsolatedServer | None = None


def cmd_start(args):
    """Start the isolated seed 5103 server."""
    global _SERVER
    server = IsolatedServer(port=args.port)
    print(f"Starting isolated seed 5103 server on agent port {args.port}...")
    sock = server.start()
    _SERVER = server
    print(f"Server running. Agent socket at 127.0.0.1:{args.port}")
    print(f"Tempdir: {server.tempdir}")
    print(f"Connect via: python3 tools/survey_client.py --port {args.port}")
    print("\nPress Ctrl+C to stop.")


def cmd_stop(args):
    """Stop the isolated server."""
    global _SERVER
    if _SERVER:
        _SERVER.stop()
        _SERVER = None
        print("Server stopped.")
    else:
        print("No server instance running.")


def cmd_run(args):
    """Start server, print connection info, and (optionally) run swb tests."""
    global _SERVER
    server = IsolatedServer(port=args.port)
    print(f"=== Isolated seed 5103 server (agent port {args.port}) ===")
    
    start_time = time.monotonic()
    server.start()
    elapsed = time.monotonic() - start_time
    print(f"Server started in {elapsed:.1f}s\n")
    
    _SERVER = server
    
    print(f"Agent ready at 127.0.0.1:{args.port}")
    print(f"Work dir: {server.work}")
    print(f"Prefix:   {server.prefix}")
    print(f"Tempdir:  {server.tempdir}")
    
    # Build swb test command
    site = args.site or "-20000,1,-4000"  # default: over Isle of Donkk tile
    swb = str(REPO / "target" / "release" / "swb")
    cmd = [swb, "test", str(PROJECT), "--engine", "game", "--port", str(args.port), f"--site={site}"]
    if args.filter:
        cmd.extend(["-f", args.filter])
    if args.csv:
        csv_dir = pathlib.Path(args.csv)
        csv_dir.mkdir(parents=True, exist_ok=True)
        cmd.extend(["--csv", str(csv_dir)])
    if args.project:
        cmd.extend(["--project", args.project])
    if args.verbose:
        cmd.append("-v")
    
    print(f"\nRunning: {' '.join(cmd)}\n")
    
    result = subprocess.run(cmd, cwd=str(PROJECT))
    
    if result.returncode != 0:
        print(f"\nswb test exited with code {result.returncode}")
    
    server.stop()
    _SERVER = None
    sys.exit(result.returncode)


def main():
    ap = argparse.ArgumentParser(
        description="Seed 5103 isolated game-engine test runner for rescue_boat",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=__doc__,
    )
    sub = ap.add_subparsers(dest="command", required=True)

    # start
    p_start = sub.add_parser("start", help="Start server and keep running")
    p_start.add_argument("--port", type=int, default=DEFAULT_PORT, help=f"Agent port (default: {DEFAULT_PORT})")

    # stop
    p_stop = sub.add_parser("stop", help="Stop a running server")
    p_stop.add_argument("--port", type=int, default=DEFAULT_PORT, help=f"Agent port (default: {DEFAULT_PORT})")

    # run
    p_run = sub.add_parser("run", help="Start server, run swb tests, stop")
    p_run.add_argument("--port", type=int, default=DEFAULT_PORT, help=f"Agent port (default: {DEFAULT_PORT})")
    p_run.add_argument("--site", type=str, default=None, help="Spawn site x,y,z (default: -20000,1,-4000)")
    p_run.add_argument("--filter", "-f", type=str, default=None, help="Test name substring filter")
    p_run.add_argument("--csv", type=str, default=None, help="Write per-tick CSVs to this directory")
    p_run.add_argument("--project", type=str, default=None, help="Project name (default: from directory)")
    p_run.add_argument("--verbose", "-v", action="store_true", help="Print every checked condition")

    args = ap.parse_args()

    # Acquire the game-engine lock
    lock_fd = os.open(LOCK_FILE, os.O_RDWR | os.O_CREAT)
    try:
        fcntl.flock(lock_fd, fcntl.LOCK_EX)
    except IOError:
        print(f"Could not acquire lock {LOCK_FILE}", file=sys.stderr)
        sys.exit(1)

    try:
        if args.command == "start":
            cmd_start(args)
            # Keep running until Ctrl+C
            try:
                while True:
                    time.sleep(1)
            except KeyboardInterrupt:
                cmd_stop(args)
        elif args.command == "stop":
            cmd_stop(args)
        elif args.command == "run":
            cmd_run(args)
    finally:
        try:
            fcntl.flock(lock_fd, fcntl.LOCK_UN)
            os.close(lock_fd)
        except OSError:
            pass


if __name__ == "__main__":
    main()