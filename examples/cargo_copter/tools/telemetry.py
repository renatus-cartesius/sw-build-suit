#!/usr/bin/env python3
"""Fetch and split the cargo copter's flight log from the swb server.

The server's CSV has no header row: each line is the server's receive time, then the logger
chip's values in the order of `COLS` in lua/logger.lua *of the build that flew*. Sessions are
not marked either; a new one starts where the tick (column 2) drops, or where the number of
fields changes (another build). See STATUS.md for the column layouts.

  python3 -I tools/telemetry.py list                 # sessions: index, rows, ticks, fields
  python3 -I tools/telemetry.py show 6 [every]        # one session as a named table
  python3 -I tools/telemetry.py csv 6 > s6.csv        # one session with a header row

SWB_SERVER (default http://192.168.10.24:8770) and SWB_LOG (default _cargo) select the log.
"""
from itertools import groupby
from statistics import median
import csv, io, os, sys, urllib.request

# Logger column layouts by field count (server time first). Add one when the logger changes.
LAYOUTS = {
    43: "ts,tick,y,ws,yaw,lr,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,charge_lf,ud,charge_rf,charge_lr,"
        "charge_rr,rps_lf,rps_rf,rps_lr,rps_rr,valid,landed,avg_rps,paired,min_charge,low,"
        "mag_lf,mag_rf,mag_lr,mag_rr,motor_lf",
    38: "ts,tick,y,ws,yaw,lr,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,charge_lf,r_lf,charge_rf,charge_lr,"
        "charge_rr,rps_lf,rps_rf,rps_lr,rps_rr,valid,landed,avg_rps,paired,min_charge,low",
    37: "ts,tick,y,ws,yaw,lr,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr,"
        "rps_lf,rps_rf,rps_lr,rps_rr,valid,landed,avg_rps",
    36: "ts,tick,y,ws,yaw,lr,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,p_lf,p_rf,p_lr,p_rr,vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr,"
        "rps_lf,rps_rf,rps_lr,rps_rr,valid,landed",
    35: "ts,tick,y,roll,yaw,pitch,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,t_lf,t_rf,t_lr,t_rr,vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr,"
        "rps_lf,rps_rf,rps_lr,rps_rr,valid",
    # Vector-pivot builds from d6de5c5 on (c_* were collectives; from c51bcb1 the same slots
    # hold the motor throttles t_*).
    31: "ts,tick,y,roll,yaw,pitch,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,c_lf,c_rf,c_lr,c_rr,vec_l,vec_r,charge,r_lf,r_rf,r_lr,r_rr,valid",
    # Propeller builds before d6de5c5 (no pivot angles). In the rigid build 0c190cb (reverted)
    # the vec_l/vec_r slots held the yaw fan throttles yaw_r/yaw_l.
    27: "ts,tick,y,roll,yaw,pitch,vx,vy,vz,wroll,wyaw,wpitch,tilt_z,tilt_x,compass,lift,"
        "pitch_cmd,roll_cmd,yaw_cmd,c_lf,c_rf,c_lr,c_rr,vec_l,vec_r,charge,valid",
    # 22 and 24 fields: the fan builds' loggers; see git history of lua/logger.lua.
}


LAYOUTS[44] = LAYOUTS[43] + ",boost"


def fetch():
    url = os.environ.get("SWB_SERVER", "http://192.168.10.24:8770") + "/api/telemetry/" + os.environ.get("SWB_LOG", "_cargo")
    with urllib.request.urlopen(url) as r:
        return [row for row in csv.reader(io.StringIO(r.read().decode())) if row]


def sessions(rows):
    out, cur, last = [], [], None
    for row in rows:
        try:
            tick = float(row[1])
        except (IndexError, ValueError):
            continue
        if cur and (tick < last or len(row) != len(cur[0])):
            out.append(cur)
            cur = []
        cur.append(row)
        last = tick
    if cur:
        out.append(cur)
    return out


def bench(rows):
    """Report each sustained command, including idle, after the initial spool transient."""
    if len(rows[0]) != 35:
        raise SystemExit("Select a Cargo Bench RPS session (35 fields).")
    corners = ("lf", "rf", "lr", "rr")
    names = LAYOUTS[35].split(",")
    data = (dict(zip(names, row)) for row in rows)
    print("ticks           commanded      LF      RF      LR      RR  (median RPS)")

    def commanded(row):
        return "+".join(c.upper() for c in corners if float(row["t_" + c]) > 0.1) or "idle"

    for label, group in groupby(data, commanded):
        block = list(group)
        start, end = int(block[0]["tick"]), int(block[-1]["tick"])
        if end - start < 60:
            continue
        tail = [row for row in block if int(row["tick"]) > end - 60]
        values = [median(float(row["rps_" + c]) for row in tail) for c in corners]
        print(f"{start:6}-{end:<6} {label:12}" + "".join(f"{v:8.2f}" for v in values))


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "list"
    ss = sessions(fetch())
    if cmd == "list":
        for i, s in enumerate(ss):
            print(f"{i:3d}  rows {len(s):5d}  ticks {s[0][1]:>6}-{s[-1][1]:<6}  fields {len(s[0])}{'' if len(s[0]) in LAYOUTS else ' (unknown layout)'}")
        return
    s = ss[int(sys.argv[2])]
    names = LAYOUTS.get(len(s[0]), ",".join(f"f{k}" for k in range(len(s[0])))).split(",")
    if cmd == "bench":
        bench(s)
    elif cmd == "csv":
        w = csv.writer(sys.stdout)
        w.writerow(names)
        w.writerows(s)
    elif cmd == "show":
        every = int(sys.argv[3]) if len(sys.argv) > 3 else 1
        print(" ".join(f"{n[:7]:>7}" for n in names[1:]))
        for row in s[::every]:
            print(" ".join(f"{float(x):7.3f}" if "." in x else f"{x:>7}" for x in row[1:]))


if __name__ == "__main__":
    main()
