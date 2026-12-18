# Linux CPython 3.12 interchange receipt, 2026-12-18

**Native compatibility passed. Production startup remains blocked by the WEPPpy pin.**
See the [decision record](../package.md), [imports and API](imports.txt),
[results](results.txt) and [startup transcripts](preflight.txt).

## Static: confirmed

Only `release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so`
was refreshed. Branch `fix/forest-native-compatibility` started at remote HEAD
`refs/heads/main`, 4a38afac97ee30eb520f355d636bd4a6e5840442.
Source 9502bcd925e4de69dce7b3fc6a4a4411dc2f018c has crate tree
`2dfdf18cc035756fab6bf5f340c7db1a7b2ad1e2`.
[Source manifest](source.sha256) covers both Cargo manifests and Rust sources.

| Build | Extension SHA-256 |
| --- | --- |
| Original at fd01cc0 and 4a38afa | `0803db0fbea346792760eff535a1912010027d3f17c4739f41598874c49133ba` |
| Clean release build of 4a38afa | `175fd507126419862ee315aebce165ec0edfbe04321de69e808aff22503a1755` |
| Source build, staged and packaged | `6c12fb0679f34551933e45ef4fcc94258deaad5f2da725f652f6feb7c3e7f023` |

The original build's documented resolution is [the earlier lock](../../../palouse-conductivity-build.lock).
The clean parent used a fresh offline workspace resolution, SHA-256
`0a14da7fd067e4775b68715bf27b8c38c7a1ddb39e8ee28127620561309637da`.
For example, memchr resolved to 2.8.4 from the earlier 2.8.3.
The [candidate lock](build.lock) SHA-256 is
`8fcbc7746db318f6dc303469940b1b591e692a47172715bb809959725f716e73`.
Removing only the direct thrift line from the wepp_interchange_rust dependency
list reproduces the clean parent lock. No package versions changed between
those two builds. Arrow array/schema and Parquet are 53.4.1, thrift 0.17.0,
Chrono 0.4.39, PyO3 0.22.6, time 0.3.55, thiserror 1.0.69, fast-float 0.2.0
and flate2 1.1.11. Peridot sibling 27f4e198a7536b4383c4735909c1ca7fba3560b7
is needed for workspace resolution.

The read-only Forest checkout cc7db4e720c83f86c62c20182c0888ecccddf811
has the same tree b65361daab4709c8aa5b3b4a2dacefd66afaa5df as main
b297c802c21e1fdabd7e9a3e4c1073698e6338ee. The release executable SHA-256
is `fcb0375e8d2628e4f5c18d3904d2072927587b9e784cd29c1f05c37f4b28c090`.
WEPPpy plan 8e219dd16cacfe284026b2d828b03a29dce4755c provides R7, R9,
the full native builder, PyArrow refresh, daily WaTAR and TotalWatSed3 facade.
Forest carries AGPL v3. Only hashes of the [retained](retained.sha256)
and [fresh](fresh.sha256) runs are retained here. The new 1,243-byte
[fixture](../../../../wepp_interchange/tests/fixtures/column-orders/README.md)
uses invented data and the upstream 60.2.0 writer. The existing HBP controls
retain their original provenance.

## Ran: confirmed

Linux x86_64, rustc 1.92.0 ded5c06cf, Cargo 1.92.0 344c4567c, LLVM 21.1.3.
Both /usr/bin/python3.12 and the WEPPpy virtualenv reported CPython 3.12.3,
SOABI cpython-312-x86_64-linux-gnu. Host PyArrow 16.1.0, DuckDB 1.1.1,
NumPy 1.26.0, pandas 2.2.2 and pytest 8.4.2. The release build finished at
23:00:31 UTC. Rechecking after source commit reused the same build.
The 15,761,192-byte ELF exports PyInit_wepp_interchange_rust.
ldd and readelf found libgcc_s.so.1, libm.so.6, libc.so.6 and
ld-linux-x86-64.so.2, no missing libraries and no RPATH or RUNPATH.
All three host builds exposed the same Python callables in fresh processes.

| Gate | Original | Clean parent | Packaged |
| --- | --- | --- | --- |
| Full catalog exact field lists | 0/58 | 0/58 | 58/58 |
| Directory refresh | 58/58 | 58/58 | 58/58 |
| Fresh H.wat fields | 0/32 | 0/32 | 32/32 |
| Fresh IDs, annual, TotalWatSed3 | bad data | bad data | [1], 2, 365 rows |
| Both HBP 2.2 daily APIs | unsupported minor | 6,574 days | 6,574 days |
| Interval header and weighted writer | unsupported minor | routing rejection | routing rejection |
| Legacy 2.0 and both 2.1 controls | 4,016 days | 4,016 days | 4,016 days |

- The 60.2.0 reader reported IEEE order alongside type-defined order on
  all 58 files and the synthetic control. Reading each unchanged footer with
  the 53.4.1 Thrift FileMetaData decoder produced InvalidData, "return value
  should have been constructed" (format.rs line 4482, unknown ColumnOrder arm).
  The clean parent failed only the two new catalog regressions, 192 passed.
  Its fmt check also reported existing differences in ashpost, hillslope_watbal,
  lib and parquet. Applied crate rustfmt. The final check passed.
- Rust passed 130 library and 20 integration tests. Staged and packaged
  Python suites each passed 194 tests with one pytz deprecation warning.
  This includes GIL heartbeat, traversal, refresh, writers, WAT, annual,
  chemistry, TotalWatSed3, Roads, AgFields, weighted PASS and AshPost.
  A host mode-000 file and an invalid footer both produced contextual
  schema_error through _build_catalog while a valid JSON sibling remained.
- [Unmodified Forest consumers](results.txt) verified ordered fields,
  descriptions, applicable units and versions. Direct scans matched too.
  DuckDB read all values in 51,138 retained rows and 3,716 fresh rows against
  PyArrow, including nullable WQ v2, Date32, empty H.ebe, watershed timing,
  inline, standalone, subset and retry files. WaTAR read 32 columns over
  365, 366 and 1,095 dates, including the correct WAT source proof.
  All 171 retained files and 51 fresh files passed before/after checks,
  including all canonical summaries. The fresh run omitted optional tc_out.
- The pinned Forest audit.py ran without --pin on five full outputs and
  five selections. Independent DuckDB reductions checked annual and daily
  values. [Additional checks](accept.py) mapped hill i to Topaz i+10.
  WEPPpy run_totalwatsed3 received isolated byte copies of only PASS, WAT,
  ELEMENT and SOIL. All 79 columns, dates, nulls and exact zeros were checked.
  The bounds follow Forest methods.md (binary64 epsilon scaled by planes,
  days and recurrence length). No source reserialization.
- Grand Lake annual depths match both 273- and 92-day periods exactly.
  Physical terminal Q is 36.666465759277344 mm for the first period and
  zero for the second. Daily PASS delivery is 3398.627685546875 m3 on
  year 1 day 1, giving named Runoff 36.66646332527865 mm. A disabled
  Forest reservoir stays zero. Numeric zeros in the legacy API retain
  recharge, peaking at 1.0281600058078766 mm on day 43 and
  0.9791087210178375 mm on dry day 41. The independent cumulative sum
  excluding day one passed. No flow changed.
- P11 used 12 OFEs, four hills, 366 days, 200 mm and daily fractions
  0.04 and 0.01. Maximum annual cache difference was 8.88e-16 mm for
  hill 4, 2001 Q. The largest daily difference was total soil water on
  2000 day 91, 315.40344911627477 versus 315.4034491162746 mm.
  Both period checksums were 84136.57181715826. Forest full-period
  Runoff was 25.326032768616567 mm and baseflow 213.9106800998146 mm.
- Forest compare.py and its independently compiled reference.rs matched
  all 10,590 dates, both APIs and auto/hbp. They checked all five sediment
  concentrations, water volumes, detachment, deposition, groundwater,
  deep seepage, midnight, padding and leap dates. Day 59/60 fixed controls
  and CRC-correct interval mutations cover alignment, class sums, truncation,
  invalid counts and unsupported layouts. Weighted composition and the
  routing-specific ag_fields_hbp_header reject even the 1,095-day dry
  interval shard. Daily 2.0 headers return the climate token and area.
- [Legacy cross-read](legacy.py) used both retained Fortran 2.1 profiles.
  All three readers read all six written files. Each profile matched
  across builds including schema metadata and 1,095 daily values per
  column. On a Xeon E5-2697 v2 the median of 31 warm six-file scans was
  1.408, 1.629 and 1.618 ms respectively. No production throughput claim.

## Worker and integration handoff

Ran: `confirmed` the [isolated worker probe](worker.sh) used the local
wepppy-rq-worker image sha256:27f3c409f45318dff99756cd854b7a03395f406da82c26dd3c0b6f9efbd4135b
with read-only mounts and network disabled. CPython 3.12.16, same SOABI,
PyArrow 23.0.1, DuckDB 1.1.1, NumPy 1.26.0, pandas 2.2.2, pytest 9.0.3.
The catalogs, WaTAR and numerical checks passed. Both environments logged
localhost Redis refusals during NoDb import. No queue, live service, image
publication, WaTAR ash recalculation or deployment was tested.

Ran: `confirmed` the unmodified preflight exited 0 on the original and 1 on
the candidate after API and origin checks. A scratch copy changing only the
expected digest passed on the candidate and rejected the original. The
worker image also rejected the new digest under the old check and passed
with the scratch pin. Keep production startup blocked until integration.

Static: `confirmed` the WEPPpy owner must replace the original digest above
with the candidate digest in docker/wepppyo3-interchange-preflight.py,
tests/docker/unit/test_wepppyo3_interchange_startup_contract.py and
docker/README.md. Replace fd01cc0c642a5c0e2703837d7708961edc458782 with
the commit **containing the refreshed binary** in docker/README.md and
WEPPPYO3_REF in docker/Dockerfile, docker/Dockerfile.test and
.github/workflows/publish-weppcloud-image.yml. Dockerfile.dev defaults to
main. Override it when qualifying a branch. Verify vendored bytes, run
startup contract tests and repeat the service preflight in the paired image
before deployment approval. Keep Forest as the owner of native reports.

## Repeat the gates

From a new task checkout beside Peridot, use the cached registry or fetch
the locked dependencies first. The parent archive needs a sibling Peridot
as well. The lock fixes dependency resolution. Build paths and toolchains
can affect digests. Use the shipped package for the digest checks.

```bash
set -euo pipefail
a=$PWD/docs/work-packages/20261218-forest-native-compatibility-001/artifacts
export PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
s=$(mktemp -d)
ln -s "$(realpath ../peridot)" "$s/peridot"
mkdir "$s/parent"
git archive 4a38afa | tar -xC "$s/parent"
sed '/^name = "wepp_interchange_rust"$/,/^]$/{/^ "thrift",$/d;}' "$a/build.lock" >"$s/parent/Cargo.lock"
(cd "$s/parent" && cargo build --release --locked --offline -p wepp_interchange_rust)
so=wepppyo3/wepp_interchange/wepp_interchange_rust.so
cp -a "$s/parent/release/linux/py312" "$s/parent-root"
stage_extension() {
    local tmp
    tmp=$(mktemp "$(dirname "$2")/.wepp_interchange_rust.so.XXXXXX")
    cp "$1" "$tmp"
    chmod 0755 "$tmp"
    mv -f "$tmp" "$2"
}
stage_extension "$s/parent/target/release/libwepp_interchange_rust.so" "$s/parent-root/$so"
sha256sum -c --quiet "$a/source.sha256"
cp "$a/build.lock" Cargo.lock
cargo fmt -p wepp_interchange_rust -- --check
cargo test --locked --offline -p wepp_interchange_rust
cargo build --release --locked --offline -p wepp_interchange_rust
r=$PWD/release/linux/py312
cp -a "$r" "$s/stage"
stage_extension target/release/libwepp_interchange_rust.so "$s/stage/$so"
py=/home/workdir/wepppy/.venv/bin/python
export WEPPPYO3_INTERCHANGE_RELEASE_ROOT="$s/stage"
export PYTHONPATH="$s/stage:/home/workdir/wepppy-forest-rs-plan"
"$py" -B -m pytest -q tests/wepp_interchange
sha256sum target/release/libwepp_interchange_rust.so "$s/stage/$so" "$r/$so"
ldd "$r/$so"
readelf -d "$r/$so"
nm -D "$r/$so" | grep PyInit
env -i HOME="$HOME" PATH="$PATH" PARENT_ROOT="$s/parent-root" \
  bash "$a/replay.sh" /tmp/nr5 /tmp/hbp22.HQgoVVhW/fixtures | tee "$s/log"
bash "$a/worker.sh" "$(awk 'NR==1{print $3}' "$s/log")"
```

The actual targeted copy used `stage_extension target/release/libwepp_interchange_rust.so "$r/$so"`
after staged testing and cmp. No copy is needed for replay. The
[replay](replay.sh) requires the local reference checkouts, the pinned
Forest target including the single input contract rlib, and two private
fixture directories. It copies inputs, runs a new connected case, checks
both negative controls and verifies all hashes again. To regenerate missing
inputs use Forest docs/work-packages/20261218_native_reporting/methods.md
(process.py plus the dry command) and 20261216_wepppyo3_hbp22/prepare.sh
at e8d59ca6e855082a7eea9e98eb5ebba8a0a2c6c6 in scratch. Keep changed
generations separate. Never use the rewriting --pin comparison for admission.
