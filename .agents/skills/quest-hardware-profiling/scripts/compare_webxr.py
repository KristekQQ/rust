"""Check stationary WebXR A/B runs from one session log + one telemetry file per arm."""
import argparse
import json
import math
import re
import statistics
from datetime import datetime
from pathlib import Path
from urllib.parse import parse_qsl, urlsplit


def require(ok, message):
    if not ok:
        raise ValueError(message)


def angle(a, b):
    require(len(a) == len(b) == 3 and all(map(math.isfinite, (*a, *b))), "invalid pose")
    norm = math.hypot(*a) * math.hypot(*b)
    require(norm > 0, "missing orientation")
    cosine = sum(x*y for x, y in zip(a, b)) / norm
    return math.degrees(math.acos(max(-1, min(1, cosine))))


def read_run(stem, args):
    data = json.loads(Path(stem + ".json").read_text())
    require(data["on"] and data["first"] and not data.get("dialog"), "no live session")
    require(not data["events"], f"session events: {data['events']}")
    if "hands" in data:
        require(data["hands"] == [True, True], "untracked controller")
    stats = data["stats"]
    require(len(stats) >= 2, "too few performance events")
    actual = stats[-1]
    fields = ("frameRate", "resolutionScale", "eyeViewports", "antialias",
              "fixedFoveation", "sceneFoveation", "depthFar", "layerKind")
    config = {k: actual[k] for k in fields}
    require([v["eye"] for v in config["eyeViewports"]] == ["left", "right"], "missing eye")
    for s in stats:
        require(s["sessionId"] == data["first"]["sessionId"], "mixed sessions")
        require(all(s[k] == config[k] for k in fields), "quality or cadence changed")
        require(s.get("presentation", data["mode"]) == data["mode"], "presentation changed")
    config.update(backend=data["backend"], mode=data["mode"])
    require(config["mode"] == data["settings"]["mode"], "presentation fallback")
    require(config["frameRate"] == data["settings"]["hz"], "refresh request not applied")
    if "url" in data:
        url = urlsplit(data["url"])
        config["scene"] = (url.path, sorted((k, v) for k, v in parse_qsl(url.query)
                                            if k != "release"))
    physics = data.get("physics")
    if physics is not None:
        require(physics["enabled"] and physics["completed"] > 0, "worker not applied")
    config["worker"] = physics is not None

    lines = [s for s in Path(stem + ".log").read_text().splitlines()
             if "VrApi" in s and "FPS=" in s]
    require(len(lines) >= args.warmup + args.samples, "short run")
    lines = lines[args.warmup:args.warmup + args.samples]
    require(len({s.split()[2] for s in lines}) == 1, "mixed VrApi pids")
    times = [datetime.strptime("2000-" + s[:18], "%Y-%m-%d %H:%M:%S.%f") for s in lines]
    require(all(.75 <= (b-a).total_seconds() <= 1.25 for a, b in zip(times, times[1:])),
            "non-contiguous VrApi samples")
    rows = [dict(re.findall(r"(?:,| )(FPS|App|Stale|Fov)=([0-9.]+(?:/[0-9]+)?)", s))
            for s in lines]
    require(all(float(r["FPS"].split("/")[1]) == config["frameRate"] for r in rows),
            "VrApi cadence disagrees with WebXR")
    require(len({r["Fov"] for r in rows}) == 1, "runtime foveation changed")
    config["Fov"] = rows[0]["Fov"]
    values = {k: round(statistics.mean(float(r[k].split("/")[0]) for r in rows), 2)
              for k in ("FPS", "App", "Stale")}
    values["workerFallbacks"] = physics["fallback"] if physics else None
    return config, [s["headForward"] for s in stats], values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", help="file path without .json or .log")
    parser.add_argument("candidate")
    parser.add_argument("--warmup", type=int, default=4)
    parser.add_argument("--samples", type=int, default=20)
    parser.add_argument("--max-angle", type=float, default=1.0, help="degrees between any two poses")
    args = parser.parse_args()
    require(args.warmup >= 0 and args.samples >= 2 and 0 <= args.max_angle <= 180, "invalid limits")
    a, left, before = read_run(args.baseline, args)
    b, right, after = read_run(args.candidate, args)
    require(a == b, "mismatched " + ", ".join(k for k in a.keys() | b.keys() if a.get(k) != b.get(k)))
    poses = left + right
    drift = max(angle(p, q) for i, p in enumerate(poses) for q in poses[:i])
    require(drift <= args.max_angle, f"view drift {drift:.2f} degrees exceeds {args.max_angle}")
    print(json.dumps(dict(mode=a["mode"], hz=a["frameRate"], eyes=a["eyeViewports"],
                          samples=args.samples, maxDegrees=round(drift, 3), before=before, after=after)))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, IndexError, OSError) as exc:
        raise SystemExit(f"Unmatched WebXR runs: {exc}") from exc
