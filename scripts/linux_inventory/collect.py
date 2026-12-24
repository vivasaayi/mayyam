"""One read-only Linux sample. Run unprivileged with python3 -I -B."""
import datetime
import ipaddress
import json
import os
import platform
import resource
import subprocess
import sys
import time
import tempfile
from pathlib import Path


def section(read):
    try:
        return {"status": "ok", "data": read()}
    except subprocess.TimeoutExpired:
        return {"status": "timeout"}
    except (OSError, subprocess.CalledProcessError):
        return {"status": "unavailable"}
    except (ValueError, KeyError, IndexError):
        return {"status": "invalid"}


def command(*args):
    return subprocess.run(args, env={"LC_ALL": "C", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin"},
                          stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, check=True, timeout=6, text=True).stdout


def memory(text):
    fields = {line.split(':')[0]: int(line.split()[1]) for line in text.splitlines()
              if line.startswith(("MemTotal:", "MemAvailable:", "SwapTotal:", "SwapFree:"))}
    return {key: fields[key] * 1024 for key in ("MemTotal", "MemAvailable", "SwapTotal", "SwapFree")}


def host():
    release = dict(line.split("=", 1) for line in Path("/etc/os-release").read_text().splitlines()
                   if line.startswith(("PRETTY_NAME=", "ID=")))
    return dict(os=release["PRETTY_NAME"].strip('"'), kernel=platform.release(),
                architecture=platform.machine(), cpus=os.cpu_count(),
                uptime_seconds=int(float(Path("/proc/uptime").read_text().split()[0])),
                load=list(os.getloadavg()), reboot_marker=Path("/run/reboot-required").exists())


def root_fs():
    fs = os.statvfs("/")
    return dict(total=fs.f_blocks * fs.f_frsize, used=(fs.f_blocks - fs.f_bfree) * fs.f_frsize,
                available=fs.f_bavail * fs.f_frsize, inodes=fs.f_files, free_inodes=fs.f_favail)


def packages(text):
    rows = []
    for line in text.splitlines():
        status, name, version = line.split("\t")
        if status == "installed":
            rows.append([name, version])
    return rows


def services(text):
    rows = []
    for line in text.splitlines():
        unit, load, active, sub, *_ = line.split()
        if not unit.endswith(".service"):
            raise ValueError()
        rows.append([unit, load, active, sub])
    return rows


def unit_files(text):
    rows = []
    for line in text.splitlines():
        unit, state, *_ = line.split()
        if not unit.endswith(".service"):
            raise ValueError()
        rows.append([unit, state])
    return rows


def reboot_packages(text):
    return [[name] for name in sorted(set(text.splitlines())) if name]


def listeners(text):
    rows = []
    for line in text.splitlines():
        proto, _, _, _, local, *_ = line.split()
        addr, port = local.rsplit(":", 1)
        addr = addr.strip("[]").split("%")[0]
        ip = None if addr == "*" else ipaddress.ip_address(addr)
        scope = ("wildcard" if ip is None or ip.is_unspecified else
                 "loopback" if ip.is_loopback else "specific")
        rows.append([proto, int(port), scope, f"IPv{ip.version}" if ip else "unspecified"])
    return rows


def containers(text):
    rows = []
    for line in text.splitlines():
        name, state, health = line.split("\t")
        if not name or not state:
            raise ValueError()
        rows.append([name, state, health or "none"])
    return rows


def disks():
    result = json.loads(command("lsblk", "-bdnJ", "-o", "NAME,TYPE,SIZE,RO"))
    return [[d["name"], int(d["size"]), "read-only" if int(d["ro"]) else "writable"]
            for d in result["blockdevices"] if d["type"] == "disk"]


def interfaces():
    result = []
    for dev in sorted(Path("/sys/class/net").iterdir()):
        result.append([dev.name, (dev / "operstate").read_text().strip(),
                       int((dev / "mtu").read_text())])
    return result


def sample():
    readers = {
        "host": host, "memory": lambda: memory(Path("/proc/meminfo").read_text()),
        "root": root_fs, "disks": disks, "interfaces": interfaces,
        "services": lambda: services(command("systemctl", "list-units", "--type=service",
                                             "--all", "--plain", "--no-legend", "--no-pager", "--full")),
        "startup": lambda: unit_files(command("systemctl", "list-unit-files", "--type=service",
                                              "--no-legend", "--no-pager", "--full")),
        "listeners": lambda: listeners(command("ss", "-H", "-lntu")),
        "packages": lambda: packages(command("dpkg-query", "-W",
                                            "-f=${db:Status-Status}\\t${binary:Package}\\t${Version}\\n")),
    }
    if Path("/run/reboot-required").exists():
        readers["reboot"] = lambda: reboot_packages(Path("/run/reboot-required.pkgs").read_text())
    start = time.monotonic()
    result = {name: section(read) for name, read in readers.items()}
    return dict(schema=1, captured=datetime.datetime.now(datetime.timezone.utc).isoformat(),
                elapsed_ms=round((time.monotonic() - start) * 1000),
                collector_peak_kib=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
                sections=result)


def docker_rows(path):
    with path.open() as source:
        info = os.fstat(source.fileno())
        if not 0 <= time.time() - info.st_mtime < 90 or info.st_size > 524288:
            raise OSError("No recent Docker sample")
        return containers(source.read(524289))


def publish(path, snapshot):
    raw = json.dumps(snapshot, separators=(",", ":"), allow_nan=False).encode()
    if len(raw) > 2 * 1024 * 1024:
        raise ValueError("Snapshot too large")
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        try:
            tmp.write(raw)
            tmp.flush()
            # Only the collector and runtime can traverse the parent directory.
            os.fchmod(tmp.fileno(), 0o644)
            os.replace(tmp.name, path)
        finally:
            Path(tmp.name).unlink(missing_ok=True)


if __name__ == "__main__":
    if sys.platform != "linux":
        sys.exit("Run on the Linux host, outside any application container.")
    snapshot = sample()
    if sys.argv[1:] == ["--publish"]:
        snapshot["sections"]["containers"] = section(
            lambda: docker_rows(Path("/run/mayyam-docker/rows.tsv")))
        for site in ("staging", "production"):
            publish(Path("/var/lib/mayyam-linux") / site / "inventory.json", snapshot)
    else:
        print(json.dumps(snapshot, separators=(",", ":"), allow_nan=False))
