#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Usage: $0 path/to/junit.xml"
  exit 2
fi

file=$1
if [ ! -f "$file" ]; then
  echo "File not found: $file" >&2
  exit 2
fi

echo "Parsing junit file: $file"

python3 - "$file" <<'PYTHON'
import sys
import xml.etree.ElementTree as ET

root = ET.parse(sys.argv[1]).getroot()
cases = list(root.iter("testcase"))
failures = sum(case.find("failure") is not None for case in cases)
errors = sum(case.find("error") is not None for case in cases)
print(f"JUnit: tests={len(cases)} failures={failures} errors={errors}")
if not cases or failures or errors:
    sys.exit(1)
PYTHON
