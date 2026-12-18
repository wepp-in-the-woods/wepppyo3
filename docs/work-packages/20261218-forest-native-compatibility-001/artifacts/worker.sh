#!/usr/bin/env bash
# Supply the private directory printed by replay.sh. No service mounts.
set -euo pipefail
s=${1:?supply replay root}
r=$PWD/release/linux/py312
plan=/home/workdir/wepppy-forest-rs-plan
pkg=/home/workdir/wepp-forest-rs-native-reporting/docs/work-packages/20261218_native_reporting
CASES=$s/cases
fresh=$s/fresh/examples/run-files
a=docs/work-packages/20261218-forest-native-compatibility-001/artifacts
image=$(docker inspect wepppy-rq-worker --format '{{.Image}}')
echo "$image"
docker run --rm --network none --read-only --tmpfs /tmp -w /tmp \
 -v "$r:/candidate:ro" -v "$plan:/plan:ro" -v "$CASES:/cases:ro" -v "$fresh:/fresh:ro" \
 -v "$pkg:/checks:ro" -v "$PWD/$a:/probes:ro" -v "$s/preflight.py:/paired.py:ro" \
 -e PYTHONPATH=/candidate:/plan -e WEPPPYO3_INTERCHANGE_RELEASE_ROOT=/candidate \
 --entrypoint /bin/bash "$image" -ec '
 py=/opt/venv/bin/python
 "$py" -B /probes/probe.py /fresh
 rc=0
 "$py" -B /plan/docker/wepppyo3-interchange-preflight.py 2>/tmp/preflight.err || rc=$?
 test "$rc" = 1
 grep -F "expected SHA256 0803db0fbea346792760eff535a1912010027d3f17c4739f41598874c49133ba, found 6c12fb0679f34551933e45ef4fcc94258deaad5f2da725f652f6feb7c3e7f023" /tmp/preflight.err
 "$py" -B /paired.py
 cases=(/cases/final/timing/examples/run-files /cases/final/subsets /cases/final/inline /cases/dry)
 "$py" -B /checks/consumers.py "${cases[@]}"
 "$py" -B /probes/accept.py "${cases[@]}" /fresh'
