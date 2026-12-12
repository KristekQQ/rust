"""Pair a development Quest with the local Slot Birds observer relay."""
import argparse
import json
import os
from pathlib import Path
import secrets
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("serial")
parser.add_argument("--config", type=Path, default=Path("output/arena-observer-config.json"))
parser.add_argument("--port", type=int, default=18866)
args = parser.parse_args()
args.config.parent.mkdir(parents=True, exist_ok=True)
if not args.config.exists():
    with os.fdopen(os.open(args.config, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as file:
        json.dump({"host":"127.0.0.1","port":args.port,"token":secrets.token_hex(16)}, file)
config = args.config.read_bytes()
port = str(int(json.loads(config)["port"]))
sdk = Path(os.environ.get("ANDROID_SDK_ROOT", Path.home() / "Library/Android/sdk"))
adb = [os.environ.get("ADB", str(sdk / "platform-tools/adb")), "-s", args.serial]
subprocess.run(adb + ["reverse", "tcp:"+port, "tcp:"+port], check=True)
subprocess.run(adb + ["shell", "run-as cz.kristek.slotbirdshunt mkdir -p files"], check=True)
subprocess.run(adb + ["shell", 'run-as cz.kristek.slotbirdshunt sh -c "cat > files/slot-birds-observer.json"'], input=config, check=True)
print("Observer paired. Launch the game to load its configuration.")
