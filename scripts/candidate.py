"""Validate the same image metadata required by the VPS playbook."""
import json
import re
import sys


def verify(image, revision):
    config = image["Config"]
    labels = config.get("Labels") or {}
    if not re.fullmatch("[a-f0-9]{40}", revision) or labels.get("org.opencontainers.image.revision") != revision:
        raise ValueError("Unexpected image revision")
    if (image["Os"], image["Architecture"]) != ("linux", "amd64"):
        raise ValueError("Expected linux/amd64")
    if config.get("User") != "10001:10001":
        raise ValueError("Unexpected runtime user")


if __name__ == "__main__":
    candidate, = json.load(sys.stdin)
    verify(candidate, sys.argv[1])
