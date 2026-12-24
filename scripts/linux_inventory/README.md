# Linux host inventory

Capture a point-in-time report from an authorized Linux host. Use Python 3.9+
on the operator machine and target, an existing SSH key and a known host key.
Prefer a normal unprivileged SSH login. When using the infra root login, the
command drops to nobody before reading the Python program from stdin.
No installation, system changes, web server or scheduled collection are required.

```sh
cd scripts/linux_inventory
out="$HOME/.local/share/mayyam-release/linux"
python3 -B report.py my-ssh-host --label 'Linux host' --out "$out"
open "$out/inventory.html"
```

Use a distinct output folder per host and capture to retain history. Reusing
the folder replaces the previous HTML and JSON. Keep both files private.
They contain software versions, unit names, interface names and port numbers.
The HTML is self-contained. No telemetry or external assets are needed.

For the shared infra VPS only, add `--key ~/.ssh/vps_admin --dockerapps` to
the command with the authorized root target. This runs a separate fixed
Docker listing under the dockerapps account. Only names, states and health
are included. It does not enumerate other Docker daemons. Do not grant
Docker access to the application. Use trusted hosts and operator credentials
only. Host self-reports cannot independently attest host integrity.

The JSON schema has version 1. Each section has a status and successful
sections include data. Exit 2 with output indicates partial collection.
Inspect status before interpreting missing rows. The collector targets
Ubuntu/Debian with systemd, procfs, sysfs, util-linux, iproute2 and dpkg.
The root disk figure is filesystem capacity available to ordinary users.
The reboot indicator checks /run/reboot-required, not security update severity.
A wildcard socket can still be protected by a firewall. This report does
not test external reachability or collect command arguments, environment
variables, raw IP addresses or container logs.

Run tests from this directory. Browser checks need Chrome and the frontend
Playwright dependency. They open the local file with networking disabled.

```sh
python3 -B -m unittest
node test_report.cjs "$out/inventory.html"
```
