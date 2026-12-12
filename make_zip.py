"""Pack the project for another PC (no venv, no caches, no scratch files)."""
import os
import zipfile

OUT = "bird1_stormsim_handoff.zip"
ROOT = "bird1_stormsim"
FILES = ["README.md", "AGENT.md", "requirements.txt", "telemetry_server.py", "tune.py", "make_zip.py",
         "copter_logging.lua", "copter_logging_v2.lua", "copter_v3_template.lua", "copter_v3.lua",
         "params.json", "tune_results.json", "flight_log.csv", "flight_log_v2.csv",
         "sim_vs_game.png", "replay_v2.html", "replay_v3.html"]
VEH = os.path.expandvars(r"%APPDATA%\Stormworks\data\vehicles")
VEHICLES = ["bird1", "bird1_log", "bird1_log_v2", "bird1_log_v3"]

with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
    for f in FILES:
        if os.path.exists(f):
            z.write(f, f"{ROOT}/{f}")
    for f in sorted(os.listdir("stormsim")):
        if f.endswith((".py", ".html", ".json")):
            z.write(os.path.join("stormsim", f), f"{ROOT}/stormsim/{f}")
    for v in VEHICLES:
        for ext in (".xml", ".png"):
            p = os.path.join(VEH, v + ext)
            if os.path.exists(p):
                z.write(p, f"{ROOT}/vehicles/{v}{ext}")
    names = z.namelist()
print(f"{OUT}: {len(names)} files, {os.path.getsize(OUT) / 1e6:.1f} MB")
for n in names:
    print("  ", n)
