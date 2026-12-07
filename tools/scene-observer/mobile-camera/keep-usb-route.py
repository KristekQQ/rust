"""Keep camera setup and signaling reachable, preferring the phone's Wi-Fi ADB."""
from pathlib import Path
import os
import socket
import subprocess
import sys
import time

ADB = Path.home() / "Library/Android/sdk/platform-tools/adb"
SERIAL = os.environ.get("MOTO_CAMERA_SERIAL")
PORTS = (18997, 19003, 19005)


def adb(server, *args, timeout=6):
    return subprocess.run([str(ADB), "-P", str(server), *args],
                          capture_output=True, text=True, timeout=timeout, check=True).stdout


def devices():
    result = []
    for server in (5041, 5037):
        try:
            with socket.create_connection(("127.0.0.1", server), timeout=.5):
                pass
            listing = adb(server, "devices", "-l")
        except (OSError, subprocess.SubprocessError):
            continue
        for line in listing.splitlines()[1:]:
            fields = line.split()
            if len(fields) < 3 or fields[1] != "device":
                continue
            name = fields[0]
            if name == SERIAL or (":" in name and "model:moto_g86_5G" in fields):
                result.append((name == SERIAL, server, name, fields[-1]))
    return sorted(result)


def restore(previous):
    for usb, server, name, transport in devices():
        key = (server, name, transport)
        try:
            if not usb and key != previous:
                if adb(server, "-s", name, "shell", "getprop", "ro.serialno").strip() != SERIAL:
                    continue
            listing = adb(server, "-s", name, "reverse", "--list")
            routes = [line.split()[-2:] for line in listing.splitlines()]
            for port in PORTS:
                pair = [f"tcp:{port}"] * 2
                if pair not in routes:
                    adb(server, "-s", name, "reverse", *pair)
            if key != previous:
                print(f"Camera routes ready via {name} ({transport})", flush=True)
            return key
        except (OSError, subprocess.SubprocessError) as error:
            print(str(error), file=sys.stderr, flush=True)
    return None


if __name__ == "__main__":
    if not SERIAL:
        sys.exit("Set MOTO_CAMERA_SERIAL to the camera phone serial.")
    previous = None
    status_path = Path(__file__).with_name("capture-route.txt")
    last_route = None
    while True:
        previous = restore(previous)
        route = ("usb" if previous[1] == SERIAL else "wifi") if previous else "offline"
        if route != last_route:
            temp = status_path.with_suffix(".tmp")
            temp.write_text(route)
            temp.replace(status_path)
            last_route = route
        time.sleep(4)
