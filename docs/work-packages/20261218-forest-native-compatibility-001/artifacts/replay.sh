#!/usr/bin/env bash
# From the task worktree. Pass the local revision 5 archive and HBP fixture root.
set -euo pipefail
archive=${1:-/tmp/nr5}
controls=${2:?supply the ten-file HBP fixture directory}
a=$(realpath "$(dirname "$0")")
s=$(mktemp -d)
echo "Private replay $s"
forest=/home/workdir/wepp-forest-rs-native-reporting
plan=/home/workdir/wepppy-forest-rs-plan
pkg=$forest/docs/work-packages/20261218_native_reporting
h=$forest/docs/work-packages/20261216_wepppyo3_hbp22
py=/home/workdir/wepppy/.venv/bin/python
r=$PWD/release/linux/py312
so=wepppyo3/wepp_interchange/wepp_interchange_rust.so
bin=$forest/target/release/wepp-forest-rs
test "$(git -C "$forest" rev-parse HEAD^{tree})" = b65361daab4709c8aa5b3b4a2dacefd66afaa5df
test "$(git -C "$plan" rev-parse HEAD)" = 8e219dd16cacfe284026b2d828b03a29dce4755c
verify() { printf '%s  %s\n' "$1" "$2" | sha256sum -c -; }
verify fcb0375e8d2628e4f5c18d3904d2072927587b9e784cd29c1f05c37f4b28c090 "$bin"
new=6c12fb0679f34551933e45ef4fcc94258deaad5f2da725f652f6feb7c3e7f023
old=0803db0fbea346792760eff535a1912010027d3f17c4739f41598874c49133ba
verify "$new" "$r/$so"
CASES=$s/cases
mkdir -p "$CASES/final" "$s/fresh/examples" "$s/fresh/tests/fixtures" "$s/hbp"
cp -a "$archive"/final/{timing,inline,subsets} "$CASES/final/"
cp -a "$archive/dry" "$CASES/"
cases=("$CASES/final/timing/examples/run-files" "$CASES/final/subsets" "$CASES/final/inline" "$CASES/dry")
(cd "$CASES" && sha256sum -c --quiet "$a/retained.sha256")
cp -R "$forest"/examples/{run-files,delicate-game} "$s/fresh/examples/"
cp -R "$forest/tests/fixtures/channel-runon" "$s/fresh/tests/fixtures/"
fresh=$s/fresh/examples/run-files
(cd "$s/fresh" && grep -v '/output/' "$a/fresh.sha256" | sha256sum -c --quiet -)
(cd "$fresh" && "$bin" hillslopes output p1.run.toml --threads 1 &&
 "$bin" watershed pw0.run.toml output --threads 1 && "$bin" totalwatsed3 output)
(cd "$s/fresh" && sha256sum -c --quiet "$a/fresh.sha256")
(cd "$controls" && cp --parents producer $(awk '{print $2}' "$h/fixtures.sha256") "$s/hbp/")
(cd "$s/hbp" && sha256sum -c --quiet "$h/fixtures.sha256")
deps=$forest/target/release/deps
rustc --edition=2024 -L dependency="$deps" \
 --extern wepp_forest_input_contract="$(echo "$deps"/libwepp_forest_input_contract-*.rlib)" \
 "$h/reference.rs" -o "$s/hbp/reference"

git archive 4a38afa release/linux/py312/wepppyo3 | tar -xC "$s"
original=$s/release/linux/py312
verify "$old" "$original/$so"
preflight=$plan/docker/wepppyo3-interchange-preflight.py
sed "s/$old/$new/" "$preflight" >"$s/preflight.py"
select_root() {
    export WEPPPYO3_INTERCHANGE_RELEASE_ROOT="$1" PYTHONPATH="$1:$plan"
}
check_rejection() {
    local rc=0
    "$py" -B "$1" 2>"$s/$2.stderr" || rc=$?
    test "$rc" = 1
    grep -F "expected SHA256 $2, found $3" "$s/$2.stderr"
}
mkdir "$s/legacy"
for root in "$original" "${PARENT_ROOT:?supply the clean parent package}" "$r"; do
    select_root "$root"
    "$py" -B "$a/probe.py" "$fresh"
    profile=parent
    flags=()
    if [[ "$root" == "$original" ]]; then
        profile=original
        flags=(--expect-rejection)
        "$py" -B "$preflight"
        check_rejection "$s/preflight.py" "$new" "$old"
    elif [[ "$root" == "$r" ]]; then
        profile=packaged
        check_rejection "$preflight" "$old" "$new"
        "$py" -B "$s/preflight.py"
        "$py" -B -m pytest -q tests/wepp_interchange
    fi
    "$py" -B "$a/legacy.py" "$s/legacy" "$profile" "$s/hbp"
    "$py" -B "$h/compare.py" "$s/hbp" "$root" "${flags[@]}"
    rc=0
    "$py" -B "$pkg/consumers.py" "${cases[@]}" >"$s/$profile.out" 2>&1 || rc=$?
    grep 'full/refresh' "$s/$profile.out"
    if [[ "$root" == "$r" ]]; then
        test "$rc" = 0
    else
        test "$rc" = 1
        grep '58 failures, first (0,' "$s/$profile.out"
    fi
done
for root in "$original" "$PARENT_ROOT" "$r"; do
    select_root "$root"
    "$py" -B "$a/legacy.py" "$s/legacy" read
done
"$py" -B "$pkg/consumers.py" "$fresh"
"$py" -B "$a/accept.py" "${cases[@]}" "$fresh"
multi=${cases[1]}
for base in "${cases[0]}" "${cases[3]}" "$fresh";do "$py" -B "$pkg/audit.py" "$base/output";done
for base in "$multi" "${cases[2]}";do "$py" -B "$pkg/audit.py" "$base/output" --gw 200 .04 .01;done
i=0
for ids in "1" "1 2" "4 3" "2 3" "4 3 1 2";do
 "$py" -B "$pkg/audit.py" "$multi/output" --gw 200 .04 .01 --subset "$multi/$i.parquet" --ids $ids
 i=$((i+1))
done
cmp "$multi/0.parquet" "$multi/retry.parquet"
cmp "$multi/4.parquet" "$multi/output/interchange/totalwatsed3.parquet"

(cd "$CASES" && sha256sum -c --quiet "$a/retained.sha256")
(cd "$s/fresh" && sha256sum -c --quiet "$a/fresh.sha256")
(cd "$s/hbp" && sha256sum -c --quiet "$h/fixtures.sha256")
echo "Verified packaged replay and source hashes"
