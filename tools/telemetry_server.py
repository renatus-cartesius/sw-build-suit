"""Tiny telemetry logger for Stormworks microcontroller Lua.

The vehicle script calls async.httpGet(8765, '/log?d=v1,v2,...') and every
request becomes one CSV row in flight_log.csv next to this file.
'/log_v2?d=...' goes to flight_log_v2.csv, and so on.
"""
import csv
import os
import socket
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlparse

PORT = 8765
HERE = os.path.dirname(os.path.abspath(__file__))

COLUMNS = [
    "tick", "target_alt", "alt",
    "pos_x", "pos_y", "pos_z",
    "roll", "yaw", "pitch",
    "vel_x", "vel_y", "vel_z",
    "rate_roll", "rate_yaw", "rate_pitch",
    "throttle", "pitch_corr", "roll_corr",
    "m1_x_plus", "m2_z_plus", "m3_x_minus", "m4_z_minus",
]

lock = threading.Lock()
logs = {}  # path suffix -> [file handle, csv writer, row count]


def get_log(suffix):
    """'/log' -> flight_log.csv, '/log_v2' -> flight_log_v2.csv."""
    if suffix not in logs:
        out = os.path.join(HERE, f"flight_log{suffix}.csv")
        new_file = not os.path.exists(out)
        fh = open(out, "a", newline="")
        writer = csv.writer(fh)
        if new_file:
            writer.writerow(["wall_time"] + COLUMNS)
            fh.flush()
        logs[suffix] = [fh, writer, 0]
    return logs[suffix]


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlparse(self.path)
        suffix = url.path[len("/log"):]
        if url.path.startswith("/log") and (suffix == "" or suffix.replace("_", "").isalnum()):
            data = parse_qs(url.query).get("d", [""])[0]
            values = data.split(",") if data else []
            with lock:
                log = get_log(suffix)
                log[1].writerow([f"{time.time():.3f}"] + values)
                log[0].flush()
                log[2] += 1
                n = log[2]
            if n % 100 == 0:
                print(f"flight_log{suffix}.csv: {n} rows", flush=True)
        body = b"ok"
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class HTTPServerV6(HTTPServer):
    address_family = socket.AF_INET6


def log_requests(handler_cls):
    """Wrap do_GET to print every request path, so we can see what arrives."""
    original = handler_cls.do_GET

    def do_GET(self):
        print(f"{self.client_address[0]} GET {self.path[:80]}", flush=True)
        original(self)

    handler_cls.do_GET = do_GET


if os.environ.get("VERBOSE"):
    log_requests(Handler)

servers = [HTTPServer(("127.0.0.1", PORT), Handler)]
try:
    servers.append(HTTPServerV6(("::1", PORT), Handler))
except OSError as e:
    print(f"IPv6 listen failed: {e}", flush=True)
for s in servers[1:]:
    threading.Thread(target=s.serve_forever, daemon=True).start()
print(f"Logging to {HERE}\\flight_log*.csv on 127.0.0.1 and ::1 port {PORT}", flush=True)
servers[0].serve_forever()
