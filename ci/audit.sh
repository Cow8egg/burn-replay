#!/usr/bin/env bash
# Usage: bash ci/audit.sh from a clean checkout. Linux amd64 CI or local Trivy.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 130' INT TERM
if [[ -n ${CI:-} || ! -x $(command -v trivy || true) ]]; then
  [[ $(uname -sm) == 'Linux x86_64' ]] || { echo 'Install Trivy 0.77.0 locally.' >&2; exit 2; }
  curl -fsSL --max-time 180 --retry 2 https://github.com/aquasecurity/trivy/releases/download/v0.77.0/trivy_0.77.0_Linux-64bit.tar.gz -o "$scratch/tool.tgz"
  echo "c9504e6ff8184b91e8e7266c84ad8538f76347f1e5488e07cb083855883cd9a6  $scratch/tool.tgz" | sha256sum -c -
  tar -xzf "$scratch/tool.tgz" -C "$scratch" trivy
  export PATH="$scratch:$PATH"
fi
trivy fs --scanners vuln,misconfig --severity HIGH,CRITICAL --exit-code 1 .
# Include maintenance advisories that do not have a CVSS severity.
python3 - <<'PY'
import json
import tomllib
from pathlib import Path
from urllib.request import Request, urlopen

locked = tomllib.loads(Path("Cargo.lock").read_text())["package"]
queries = [{"package": {"name": pkg["name"], "ecosystem": "crates.io"}, "version": pkg["version"]}
           for pkg in locked if "source" in pkg]
request = Request("https://api.osv.dev/v1/querybatch", json.dumps({"queries": queries}).encode(),
                  {"Content-Type": "application/json"})
with urlopen(request, timeout=60) as response:
    results = json.load(response)["results"]
if not queries or len(results) != len(queries):
    raise SystemExit("OSV inventory incomplete")
for item, result in zip(queries, results):
    for advisory in result.get("vulns", []):
        print(item["package"]["name"], advisory["id"])
if any(results):
    raise SystemExit("Review OSV advisories before release")
print("Checked locked crates:", len(results))
PY
