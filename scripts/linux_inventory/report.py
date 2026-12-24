"""Run on the operator machine. Keep the output private."""
import argparse
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from collect import containers, section

HERE = Path(__file__).resolve().parent


def render(snapshot):
    data = json.dumps(snapshot, ensure_ascii=True, allow_nan=False).replace("<", r"\u003c")
    return (HERE / "inventory.html").read_text().replace("__SNAPSHOT__", data)


def capture(target, key, label, dockerapps):
    if not re.fullmatch(r"[a-zA-Z0-9_.@:-]+", target) or target.startswith("-"):
        raise ValueError("Invalid SSH target")
    ssh = ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
           "-o", "ForwardAgent=no", "-o", "ClearAllForwardings=yes", "-o", "ConnectTimeout=10"]
    if key:
        ssh += ["-o", "IdentitiesOnly=yes", "-i", key]
    ssh.append(target)
    cmd = 'cd / && if [ "$(id -u)" = 0 ]; then exec runuser -u nobody -- python3 -I -B -; else exec python3 -I -B -; fi'
    raw = subprocess.check_output([*ssh, cmd], input=(HERE / "collect.py").read_bytes(), timeout=45)
    snapshot = json.loads(raw)
    if snapshot["schema"] != 1:
        raise ValueError("Unsupported snapshot")
    snapshot["label"] = label
    if dockerapps:
        # Separate, fixed operator query. No socket or credentials passed to the collector.
        def docker():
            cmd = """cd / && u=$(id -u dockerapps) && runuser -u dockerapps -- env DOCKER_HOST=unix:///run/user/$u/docker.sock docker ps -a --format '{{.Names}}\\t{{.State}}\\t{{.HealthStatus}}'"""
            return containers(subprocess.check_output([*ssh, cmd], timeout=20, text=True))
        snapshot["sections"]["containers"] = section(docker)
    return snapshot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="SSH host or user@host")
    parser.add_argument("--key")
    parser.add_argument("--label", required=True)
    parser.add_argument("--dockerapps", action="store_true", help="Also query the infra rootless Docker account")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    snapshot = capture(args.target, args.key, args.label, args.dockerapps)
    args.out.mkdir(parents=True, exist_ok=True)
    for name, body in [("inventory.json", json.dumps(snapshot, indent=2)), ("inventory.html", render(snapshot))]:
        with tempfile.NamedTemporaryFile(mode="w", dir=args.out, delete=False) as tmp:
            tmp.write(body)
        os.replace(tmp.name, args.out / name)
    for name, part in snapshot["sections"].items():
        print(name, part["status"], len(part["data"]) if isinstance(part.get("data"), list) else "")
    if any(part["status"] != "ok" for part in snapshot["sections"].values()):
        raise SystemExit(2)


if __name__ == "__main__":
    main()
