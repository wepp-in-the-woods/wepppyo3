# Release Provenance

This document defines the current deployable package layout and the provenance
gaps that should be closed by a future implementation package. It does not
change release mechanics by itself.

## Canonical Deployable Package

`confirmed`: The canonical deployable package is:

```text
release/linux/py312/wepppyo3/
```

That tree is what production WEPPpy imports. The source crates under the repo
root are not directly imported by WEPPpy until built shared objects are copied
into the release tree or installed into the runtime environment.

Expected shared objects:

| Python module | Shared object |
| --- | --- |
| `wepppyo3.climate` | `climate/cli_revision_rust.so` |
| `wepppyo3.raster_characteristics` | `raster_characteristics/raster_characteristics_rust.so` |
| `wepppyo3.roads_flowpath` | `roads_flowpath/roads_flowpath_rust.so` |
| `wepppyo3.sbs_map` | `sbs_map/sbs_map_rust.so` |
| `wepppyo3.swat_interchange` | `swat_interchange/swat_interchange_rust.so` |
| `wepppyo3.swat_utils` | `swat_utils/swat_utils_rust.so` |
| `wepppyo3.watershed_abstraction` | `watershed_abstraction/watershed_abstraction_rust.so` |
| `wepppyo3.wepp_interchange` | `wepp_interchange/wepp_interchange_rust.so` |
| `wepppyo3.wepp_viz` | `wepp_viz/wepp_viz_rust.so` |

Generated `__pycache__` files may exist after imports, but they are not source
or release provenance artifacts.

## Current Version Signal

`confirmed`: `release/linux/py312/wepppyo3/__init__.py` currently exposes a
package `__version__` string.

`confirmed`: most Rust crates currently use crate version `0.1.0`.

`inference`: these signals are useful for human orientation but insufficient for
binary provenance. They do not identify the source commit, exact build command,
Python ABI, GDAL/PROJ versions, or hash of each deployed shared object.

## Manual Build and Copy Flow

Current documented flow:

```sh
cd /workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=$PYO3_PYTHON
cargo build --release
```

Refresh each `target/release/lib*_rust.so` into its corresponding
`release/linux/py312/wepppyo3/<module>/` path through a same-directory temporary
file and atomic rename, as shown in the root README. Never truncate or overwrite
a shared object in place while a process may have it mapped; restart target
services after the atomic refresh.

Except for a targeted refresh recorded below, this package process does not
rebuild or replace shared objects implicitly.

## HBP 3.0 recharge reader for Linux Python 3.12 (2026-12-28 UTC)

`confirmed` - Targeted refresh of `wepp_interchange` from
`7c8887756ff81ffc80f408b4d86dd9e94c8b2898` on x86-64 Linux. CPython
3.12.3, PyO3 0.22.6, Rust and Cargo 1.92.0. Use the
[build lock](recharge-interchange-build.lock) as Cargo.lock with the
sibling Peridot checkout at `27f4e198a7536b4383c4735909c1ca7fba3560b7`.
The host supplied GDAL 3.10.1 and PROJ 9.4.1. The package exports
`read_recharge_hbp`, `read_recharge_hbp_bytes` and `recharge_capabilities`.
Only the interchange module and its Python exports changed in the release.

```sh
export PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo build --locked --offline --release -p wepp_interchange_rust
cargo test --locked --offline -p wepp_interchange_rust
dst=release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
stage=$(mktemp "$dst.XXXXXX")
install -m 755 target/release/libwepp_interchange_rust.so "$stage" && mv -T "$stage" "$dst"
sha256sum "$dst"
PYTHONPATH="$PWD/release/linux/py312" python3.12 -B -m pytest -q tests/wepp_interchange
```

The module SHA-256 is
`1b29710a35a14aee9fd415b2d12c9199f9b6815ac0ad82b48832b04d4be7ae63`.
The previous module was
`e0f31c94583ab0cbae81f3c3f13e004b8834843716c92310f8fd4a93afc18cc0`.
Install the binary by atomic rename before updating the package exports.
Retain both prior files together for rollback.

All 152 Rust tests and 200 Python interchange tests passed. The packaged
module passed the Forest-RS `5caff6c2` GW3 harness against all 48 GW2
pass files and six network scenarios with WEPPpy `3273a3095`. Path and
byte reads also passed the fixture matrix in the WEPPpy host environment
and the Forest development containers for WEPPcloud, the RQ engine and
an RQ worker. The positive writer and router declarations in the harness
remain synthetic. This release advertises reader support only.

## Forest survey API 2 for isolated R10 (2026-12-30 UTC)

Linux CPython 3.12 package from 5cc9973b6cd59058d657b995ad67ce01e1cc26e2.
Only forest_soils.so changed. The [survey catalog](../forest_soils/README.md)
adds SURVEY_API_VERSION 2 while retaining API_VERSION 1 and native
Rosetta 0.1.0. This is the exact binary used for the R7–R10 checks.
Its review outcomes can prevent building a complete watershed. CONUS
fallbacks and revised surface material classification remain separate work.

- SHA-256 of forest_soils.so is `5e32c6c00dde9539cb9ef2fb28e743523e05eadbf7cbfcfe5e986e8099f660d9`.
- Rust 1.92.0, local workspace lock SHA-256 `7dcaf027e0afd83949a82908527ed1929af79b591601c25426d71729de05b9e4`.
- Used the build and atomic copy procedure below with Cargo --locked and
  --offline. Ten Rust tests, strict Clippy and five packaged Python tests
  passed. Verified both version fields from the staged Python 3.12 import.
  The HBP 3.0 reader is unchanged.

## Native Rosetta in forest_soils (2026-12-29 UTC)

Confirmed on x86-64 Linux with the build commands below, Python 3.12.3,
Rust 1.92.0 and PyO3 0.22.6. Source and binary ship in this same commit
based on 190f86a. The API 1 extension now declares ROSETTA_PTF_VERSION
0.1.0. The crates.io archive for rosetta-ptf includes the source, weights
and [license](../release/linux/py312/wepppyo3/rosetta-ptf-LICENSE).
Fetch the crate with Cargo before an offline build.

- Crate SHA-256 `a3c91d3e17c81413b48d6e5b39fa075d442ca70e18265f6d8a99c5b1b37cc517`.
- forest_soils.so SHA-256 `3d247520242bdbdca732cf7631e16773d53b86d58b248ffcb9643ad7b9c8e1bc`.
- Five Rust tests, strict Clippy and five release tests passed. With WEPPpy
  0f916a89a, 94 Blackwood and 27 Cedar cached V7778 bodies matched the
  earlier binary byte for byte. No other extension changed.

## Forest soil extension for Linux Python 3.12 (2026-12-27 UTC)

[API 1](../forest_soils/README.md) ships as a direct PyO3 extension at
`release/linux/py312/wepppyo3/forest_soils.so`. Source revision
`3ca7c7756cd0cb546d2197279e60c526b2ab19a9`, x86-64 Linux, Python 3.12.3,
rustc and Cargo 1.92.0, PyO3 0.22.6 with abi3-py312. SHA-256 of the new file
is `1ddb374e5a5bb3aa960c9a3d8087e8e8f8d73bb7930ce88f18f51a9b60481c74`.
All other release files retain their previous bytes.

```sh
export PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo test --offline -p forest_soils
cargo clippy --offline -p forest_soils --all-targets -- -D warnings
cargo build --offline --release -p forest_soils --features extension-module
dst=release/linux/py312/wepppyo3/forest_soils.so
stage=$(mktemp "$dst.XXXXXX")
install -m 755 target/release/libforest_soils.so "$stage" && mv -T "$stage" "$dst"
sha256sum "$dst"
PYTHONPATH="$PWD/release/linux/py312" python3.12 -m pytest -q tests/forest_soils
```

Four Rust tests and two release import tests passed. Strict Clippy passed.
The WEPPpy consumer still needs a separate Forest-RS resolver for specialization.
The artifact alone does not enable the preset or change production defaults.

## Latest Refresh Evidence (py312)

### Roads WBT flow direction, 2026-10-26

Paired WEPPpy contract checkpoint: `3a542d939`. Built only roads_flowpath_rust
with Python 3.12 and atomically refreshed its canonical shared object. The
[build receipt](roads-flow-direction-release-20261026.json) records source,
Peridot and binary identities. [Input contract](roads-flow-direction.md) preserves
TOPAZ default callers and adds explicit WBT normalization used by WEPPpy Roads.
All 23 native Python tests pass on the host, including CLI parity; 22 non-CLI
tests also pass in the WEPPpy container (cargo is not installed there). Cargo
crate test compilation passes; the crate contains no Rust unit tests. Local
release refresh only; production deployment and service restarts are excluded.


### Query catalog refresh, 2026-10-23

Paired WEPPpy contract checkpoint: `dc2b2ddbe`. The targeted interchange build
releases the GIL during catalog traversal and excludes refresh maintenance
records from query datasets. The public Python signature and dataset schemas
are preserved. The [build receipt](query-catalog-refresh-release-20261023.json)
records source hashes, existing calendar/HBP edits included in the build,
commands and binary hash. Shared-object publication uses same-directory staging
and atomic rename; no production service is restarted or deployed.


### Roads modeled-area accounting, 2026-10-22

The paired WEPPpy checkpoint is `83f7410e8`. The targeted interchange build adds
Roads geometry, weighted PASS and source-qualified water APIs. See
[API documentation](roads-modeled-area-accounting.md) and the exact
[build receipt](roads-accounting-release-20261022.json).
The receipt records the base revision, changed-source hashes and pre-existing
calendar/HBP source edits included in the local binary. Those unrelated source
edits are not part of the Roads task commit. This is a local paired release
refresh, not production deployment.


### PASS components v3 and composition, 2026-10-09

Source: c3d8481d1c7dcaf59dceb37d9ea2e860b89f4307 on main. Rebuilt only
wepp_interchange_rust and atomically refreshed its canonical py312 artifact.
SHA-256: 06319303a2337cc75a3c57eb594161565d8a2af1d58cee18c17abcfe6eea8cf8.
This pairs with WEPP 261009. Public columns and Python signatures are unchanged.
The reader accepts legacy and v3 PASS; composition preserves source operands.
Mixed-version composition fails explicitly. See [contract](pass-components-v3.md).

Commands: PYO3_PYTHON=/home/workdir/wepppy/.venv/bin/python and
RUSTFLAGS='-C link-arg=-lpython3.12' with cargo test --offline -p
wepp_interchange_rust (104 unit and 17 integration tests passed), then
cargo build --release --offline -p wepp_interchange_rust -j4.
Formatting and installed import/hash preflight pass. A pre-existing unused_mut
warning in totalwatsed tests remains. No other module was rebuilt or replaced.
WEPPpy's startup pin is updated in the coordinated release; deployment remains
pending mutation and disturbed-parameterization studies.

### Targeted Refresh: widened hillslope SOIL OFE recovery

`confirmed`: On 2026-08-03, the `wepp_interchange` shared object was rebuilt
from source based on commit `926cf1652883`. Hillslope SOIL fixed-width
recovery now accepts both the historical `i2` and current `i5` OFE layouts and
requires every reconstructed field to be numeric before accepting a layout.
The exact `manual-rustle` failure row from `wepp_260727` is retained as a
regression fixture and includes the trailing `TSMF` field.

Validation passed:

- `cargo fmt -p wepp_interchange_rust -- --check`;
- `cargo check -p wepp_interchange_rust`;
- `RUSTFLAGS='-C link-arg=-lpython3.12' cargo test -p
  wepp_interchange_rust`: 93 unit and 17 TC_OUT integration tests passed;
- release-tree fixed-width Python tests: 3 passed; and
- the complete 36,525-row production `H111.soil.dat` converted with zero
  rejected records.

The canonical Python package version was advanced to `2026.08.03`. WEPPpy
pins this artifact hash in its service-start preflight.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `9607fb39ee82aca6f00946a8b9100932155a4ef8e3a78e7f2a483d9421c31a77` |

### Targeted Refresh: widened WEPP deep-percolation output

`confirmed`: On 2026-07-24, the `wepp_interchange` shared object was rebuilt
from source commit `f8648d57d7e754f10b83cfcac66e697afe6f5d15`. The parser
continues to accept the legacy two-decimal hillslope WAT representation and
also accepts the widened scientific-notation `Dp` field without shifting
`UpStrmQ`, `SubRIn`, or later fields.

Build and atomic refresh commands:

```sh
cd /home/workdir/wepppyo3
PYO3_PYTHON=/usr/bin/python3.12 \
  PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 \
  cargo build -p wepp_interchange_rust --release
dst=release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
tmp=$(mktemp "$(dirname "$dst")/.wepp_interchange_rust.so.XXXXXX")
cp target/release/libwepp_interchange_rust.so "$tmp"
chmod 0755 "$tmp"
mv -f "$tmp" "$dst"
```

`confirmed`: validation passed:

- `cargo fmt -p wepp_interchange_rust -- --check`;
- `cargo check -p wepp_interchange_rust`;
- `RUSTFLAGS='-C link-arg=-lpython3.12' cargo test -p
  wepp_interchange_rust`: 83 unit and 17 TC_OUT integration tests passed;
- canonical release-tree import succeeded; and
- canonical release-tree `tests/wepp_interchange`: 46 tests passed with one
  unrelated `pytz` deprecation warning.

Build environment: Python 3.12.3, rustc 1.92.0, and cargo 1.92.0.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `de0c1bdc8cc5e5e0ccebb8b1b6bbfe1b519c9746601721a62f42a96774b5b18f` |

### Targeted Refresh: bounded categorical SSURGO candidate support

`confirmed`: On 2026-07-22, the `raster_characteristics` shared object was
rebuilt from source commit `3aedb43bd7305e82876e26acb443436591ba5787`. The
release adds native crop-to-padded-reference, WGS84-radius categorical support,
categorical metadata inspection, and batched intersecting key/category centroids.
These are generic raster primitives; WEPPpy supplies SSURGO provenance and
fallback policy. The intersection primitive derives a raw category location
inside its supplied project key, without iterating raster cells in Python.

Build and validation commands:

```sh
cd /home/workdir/wepppyo3
cargo fmt -p raster_characteristics_rust -- --check
cargo check -p raster_characteristics_rust
RUSTFLAGS='-C link-arg=-lpython3.12' cargo test -p raster_characteristics_rust --lib
cargo build --release -p raster_characteristics_rust
```

`confirmed`: formatting and `cargo check` passed; the changed crate's seven
Rust tests passed with the explicit host PyO3 link argument; and imports of
the four new functions passed from the canonical release tree. The ordinary
host `cargo test` linker limitation remains documented below; no new external
dependency was introduced.

| Shared object | SHA256 |
| --- | --- |
| `raster_characteristics/raster_characteristics_rust.so` | `4d5700bde43b515f91098a5a9b6b1f5c18a3dbb74d393bcf8bde811d9abd2c3e` |

### Targeted Refresh: dedicated AgFields sub-field interchange writers

`confirmed`: On 2026-07-16, the `wepp_interchange` shared object was rebuilt
from the local implementation worktree based on source commit
`4d3c060a27133b9bd7335de3e1dee4d680db0fcf`. The additive release exports six
`ag_fields_hillslope_*_files_to_parquet` functions for PASS/HBP, EBE, ELEMENT,
LOSS, SOIL, and WAT. Each accepts coupled `(path, field_id, sub_field_id)`
descriptors, rejects invalid or mismatched identity, and emits required
`field_id` and `sub_field_id` columns with
`dataset_kind=ag_fields_hillslope` and `ag_fields_schema_version=1`. The six
ordinary writer signatures and schemas are unchanged.

The candidate was built with:

```sh
cd /home/workdir/wepppyo3
cargo build --release -p wepp_interchange_rust
```

The operator installed the candidate with a same-directory atomic replacement;
the shared object was not overwritten in place. Canonical import and all six
new signatures were then verified from
`release/linux/py312/wepppyo3/wepp_interchange/`.

`confirmed`: validation passed:

- `cargo fmt -p wepp_interchange_rust -- --check`;
- `cargo check -p wepp_interchange_rust` and full-workspace `cargo check`;
- `cargo test -p wepp_interchange_rust`: 80 unit and 16 TC_OUT integration
  tests passed;
- canonical release-tree `tests/wepp_interchange`: 46 tests passed with one
  unrelated `pytz` deprecation warning; and
- all six ordinary three-source goldens retained full Arrow table, exact
  schema/metadata, source-order, and row-group parity.

`confirmed`: full-workspace `cargo test` remains unavailable in this host
configuration because unrelated PyO3 crate test binaries fail to link Python C
API symbols. The changed crate's complete Rust and release-tree Python suites
pass. Full-workspace formatting also reports only preexisting formatting drift
under `swat_interchange` and `swat_utils`; the changed crate passes its format
gate.

Build environment: Python 3.12.3, rustc 1.92.0, and cargo 1.92.0.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `8c42edd0a8e1b03bdaf423355a12414180c709efaac3e379e5dd23e6cc77214e` |

### Targeted Refresh: failure-atomic native interchange publication

`confirmed`: the `wepp_interchange` shared object was rebuilt from source commit
`5819cb3d124cb65e253445cb1b2e83d22df9b4e2` on 2026-07-15. Native Parquet
writers now allocate collision-resistant same-directory staging paths, remove
incomplete stages, count physical row groups, and serialize publishers. The
two-file watershed PASS and eight-file watershed LOSS operations stage every
output before publication and restore the prior generation if a later rename
fails. Their path updates remain sequential, so this guarantee is
failure-atomic rollback rather than simultaneous multi-path visibility.

Build and atomic refresh commands:

```sh
cd /home/workdir/wepppyo3
cargo build -p wepp_interchange_rust --release
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/.wepp_interchange_rust.so.new
mv release/linux/py312/wepppyo3/wepp_interchange/.wepp_interchange_rust.so.new \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
```

`confirmed`: validation passed before and after the refresh:

- `cargo fmt --check -p wepp_interchange_rust`;
- `cargo check -p wepp_interchange_rust`;
- `cargo test -p wepp_interchange_rust`: 68 unit and 16 TC_OUT integration
  tests passed; and
- release-tree Python tests: 22 passed.

Build environment: Python 3.12.3, rustc 1.92.0, and cargo 1.92.0.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `7419203c8b91db1b595590b7c9a28040662d5fad9fdf8b182a17c85a76d518e4` |

### Targeted Refresh: required native interchange data plane

`confirmed`: the `wepp_interchange` shared object was rebuilt from source commit
`942adff` on 2026-07-15. The release adds ordered direct-to-Parquet writers for
hillslope PASS/HBP, EBE, ELEMENT, LOSS, and SOIL; adds native TC_OUT outlet
selection/writing; moves PASS climate-hint extraction and watershed EBE outlet
inference/channel-peak auditing into Rust; and retains the existing direct WAT
and watershed writers. WEPPpy can now require one native parser/writer data
plane without returning report records through Python.

Build and atomic refresh commands:

```sh
cd /home/workdir/wepppyo3
PYO3_PYTHON=/usr/bin/python3.12 \
  PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 \
  cargo build -p wepp_interchange_rust --release
dst=release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
tmp=$(mktemp "$(dirname "$dst")/.wepp_interchange_rust.so.XXXXXX")
cp target/release/libwepp_interchange_rust.so "$tmp"
chmod --reference="$dst" "$tmp"
mv -f "$tmp" "$dst"
```

`confirmed`: validation passed before the refresh:

- `cargo check -p wepp_interchange_rust`;
- `cargo test -p wepp_interchange_rust`: 59 unit and 10 TC_OUT integration
  tests passed;
- seven focused bulk-writer Rust regressions passed; and
- five release-tree Python API/schema/order tests passed against a temporary
  package containing the rebuilt shared object.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `92b180d5bc383165eb71e767285bfab1cd3ad24d48fe356145aef645bc185163` |

### Targeted Refresh: bounded direct hillslope WAT Parquet

`confirmed`: the `wepp_interchange` shared object was rebuilt from source commit
`361c9ac` on 2026-07-15. The additive
`hillslope_wat_files_to_parquet` API consumes a source-ordered file list, loads
the climate calendar once, parses one hillslope at a time into compact Rust Arrow
arrays, and writes each source as the next Parquet row group. It avoids returning
full multi-OFE WAT tables through Python process-pool futures while preserving the
existing schema, source order, Snappy compression, and atomic output replacement.

Build and atomic refresh commands:

```sh
cd /home/workdir/wepppyo3
cargo build -p wepp_interchange_rust --release
dst=release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
tmp=$(mktemp "$(dirname "$dst")/.wepp_interchange_rust.so.XXXXXX")
cp target/release/libwepp_interchange_rust.so "$tmp"
chmod 0755 "$tmp"
mv -f "$tmp" "$dst"
```

`confirmed`: validation passed:

- `cargo test -p wepp_interchange_rust`: 45 passed;
- the release-tree direct multi-file WAT API test passed;
- WEPPpy schema/value parity with the Python reference passed; and
- the generated 25,567,139,478-byte Hybrid WAT corpus wrote
  `H.wat.parquet` in 571.737 seconds while sampled worker-cgroup anonymous
  memory peaked at 489,709,568 bytes, with no OOM event.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `6ea01a3983de350a6029c4fce47bd59d8a0d2fad927feecf00cf7cb958d3bdd1` |

### Targeted Refresh: schema-compatible UTF-8 interchange batches

`confirmed`: the `wepp_interchange` shared object was rebuilt from source commit
`a9403b889257` at `2026-07-15T02:47:35Z`. The writer now supplies plain Arrow
`Utf8` arrays for schemas that declare `Utf8`; Parquet dictionary encoding remains
enabled in the writer properties. This repairs the non-empty watershed PASS/LOSS
failure without changing the public Arrow schema.

Build and atomic refresh commands:

```sh
cd /home/workdir/wepppyo3
cargo build -p wepp_interchange_rust --release
dst=release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
tmp=$(mktemp "$(dirname "$dst")/.wepp_interchange_rust.so.XXXXXX")
cp target/release/libwepp_interchange_rust.so "$tmp"
chmod 0755 "$tmp"
mv -f "$tmp" "$dst"
```

`confirmed`: validation passed:

- `cargo test -p wepp_interchange_rust`: 44 passed;
- the new non-empty UTF-8 Parquet regression passed;
- generated Concept 1 LOSS conversion completed in 0.386 seconds at 76,176 KiB
  peak RSS;
- generated Concept 1 PASS conversion produced 22,002,030 event rows and 3,543
  metadata rows in 78.011 seconds at 435,296 KiB peak RSS; and
- streaming comparison with the Python fallback found equal metadata-bearing
  schemas and equal event values across 89 batches of at most 250,000 rows.

`confirmed`: an earlier in-place copy while the completed Concept 1 Python
process still mapped the old shared object caused that wrapper process to exit
139 during interpreter teardown. The generated result and durable terminal state
were already complete. The artifact was subsequently reinstalled by
same-directory atomic rename, and the root README now makes that release rule
explicit.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `d7a8ba031eed323d35c88f899a156230372ae1d582f516d8bfd4ef43d5a00bfb` |

### Targeted Refresh: explicit-breakpoint AgFields slope segmentation

`confirmed`: the `wepp_interchange` shared object was rebuilt from source commit
`9c84643` at `2026-07-14T18:04:15Z`. The additive
`segment_single_ofe_slope_at_breakpoints` API validates a closed sequence from
zero to one, supports one through 20 OFEs, preserves the source profile length,
and optionally sets the accepted target width. The existing automatic segmenter
is unchanged.

Build and copy commands:

```sh
cd /home/workdir/wepppyo3
PYO3_PYTHON=/usr/bin/python3.12 \
  PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 \
  cargo build -p wepp_interchange_rust --release
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
```

`confirmed`: crate validation passed with 43 tests, including explicit irregular
breakpoints, length/width preservation, and invalid-boundary/limit cases. The
release-tree Python import and slope tests also passed.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `776703694245aa092f6f1972cbd539dddb2ca0f4c054afa04d7e25f863a745f6` |

### Acceptance Correction Refresh: `wepp_interchange` weighted PASS semantics

`confirmed`: the `wepp_interchange` shared object was rebuilt from acceptance
correction commit `6eaa699` at `2026-07-13T23:07:36Z`. That commit follows release
commit `96c028f` and source implementation commit `2779b41`.

The correction preserves signed `tdep` values emitted by WEPP and preserves finite
nonnegative particle-flow component vectors without requiring their serialized sum
to equal one. Both behaviors are grounded in the WEPP producer/consumer sources and
were exposed by full-project acceptance before the final successful run.

`confirmed`: final validation passed:

- `cargo test -p wepp_interchange_rust`: 41 passed;
- release-tree weighted Python tests: two passed;
- exact parent-86 signed-deposition replay: passed;
- exact parent-158 particle-vector replay: passed; and
- exhaustive release-tree replay over all 1,869 affected acceptance parents:
  passed, with maximum event budget ratio `0.9999999999305551`.

`confirmed`: the final authenticated WEPPpy RQ job
`2fc269a6-12f8-4d74-a876-0619b2ea3cf7` completed all 3,543 parent PASS files,
watershed WEPP, and interchange using this release artifact.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `5d8e1251d84aed97af358d4473413b089a001de000523fbcd41bf9ffba864db3` |

### Targeted Refresh: `wepp_interchange` AgFields weighted PASS API

`confirmed`: the `wepp_interchange` shared object was rebuilt from the local
AgFields weighted-PASS implementation from source commit `2779b41` at
`2026-07-13T21:16:36Z` using:

```sh
cd /home/workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo build -p wepp_interchange_rust --release
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
```

`confirmed`: crate validation passed with 39 tests, including the unchanged Roads
combiner suite and additive weighted identities, validation, serialization closure,
and atomic-output cases.

`confirmed`: the release-tree import and Python API test passed:

```sh
PYTHONPATH=/home/workdir/wepppyo3/release/linux/py312 python3.12 -c \
  "from wepppyo3.wepp_interchange import combine_weighted_hillslope_pass_files; print('ok')"
PYTHONPATH=/home/workdir/wepppyo3/release/linux/py312 python3.12 -m pytest -q \
  tests/wepp_interchange/test_weighted_hillslope_pass.py
```

The exported signature is:

```text
(sources, out_pass, target_area_m2, output_climate_token, strategy="ag_fields_v1")
```

`confirmed`: refreshed `wepp_interchange` SHA256:

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `8c94041776a66968aab302ee20fa1b85d6e53c0b0ca3ffec234ffb84247b5d6f` |

### Full Refresh: Arrow-RS migration package closure

`confirmed`: release tree refreshed from local source commit `8951b50` at
`2026-05-25T20:34:46Z` using:

```sh
cd /workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=$PYO3_PYTHON
cargo build --release
```

`confirmed`: shared objects copied from `target/release/` to
`release/linux/py312/wepppyo3/` module paths.

`confirmed`: import verification succeeded from the release tree:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 - <<'PY'
import wepppyo3.climate.cli_revision_rust
import wepppyo3.raster_characteristics.raster_characteristics_rust
import wepppyo3.roads_flowpath.roads_flowpath_rust
import wepppyo3.sbs_map.sbs_map_rust
import wepppyo3.swat_interchange.swat_interchange_rust
import wepppyo3.swat_utils.swat_utils_rust
import wepppyo3.watershed_abstraction.watershed_abstraction_rust
import wepppyo3.wepp_interchange.wepp_interchange_rust
import wepppyo3.wepp_viz.wepp_viz_rust
print("ok")
PY
```

`confirmed`: `sha256sum` for refreshed shared objects:

| Shared object | SHA256 |
| --- | --- |
| `climate/cli_revision_rust.so` | `98988e98022d1bdf56865c044c544830c3d4d639a0e6279c9ac6c6c15e70118c` |
| `raster_characteristics/raster_characteristics_rust.so` | `68debbea97c4e9e5abcf5d1421ceceadda5dd12a3eacf7cd5d1404bbfb307ebc` |
| `roads_flowpath/roads_flowpath_rust.so` | `58d0433a52d99630d607f6e5be198b8bcf2e3fb0d93cb395e29027c2e4968e45` |
| `sbs_map/sbs_map_rust.so` | `17a255f2f72dba49fa9d2d7c41125c82538227ac1b0eff1cf8cef0130fe4ea84` |
| `swat_interchange/swat_interchange_rust.so` | `fb7d1eaaeb9b4ba2df452b07e9d01479fb5fe526f67dfb08f1247dc032129275` |
| `swat_utils/swat_utils_rust.so` | `58c80622da9bef7f08c239a02a37c089143e22e4168d19efa96e692b486c5676` |
| `watershed_abstraction/watershed_abstraction_rust.so` | `fdfc13683d700a9456a517d30f4d2b359f8b8529598704aca686c11c2117dc80` |
| `wepp_interchange/wepp_interchange_rust.so` | `8d60b9b7acd232564827022393623c2d3c88c669209560cbcec587c23738a446` |
| `wepp_viz/wepp_viz_rust.so` | `a0e06b79c8ecd7b13616eecb1280e41543939d7114e1532f09bf95494160d301` |

### Targeted Refresh: `raster_characteristics` deterministic-order hardening

`confirmed`: `raster_characteristics` shared object refreshed on
`2026-05-13T03:32Z` using:

```sh
cd /workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=$PYO3_PYTHON
cargo build -p raster_characteristics_rust --release
```

`confirmed`: copied refreshed artifact:

```sh
cp target/release/libraster_characteristics_rust.so \
  release/linux/py312/wepppyo3/raster_characteristics/raster_characteristics_rust.so
```

`confirmed`: runtime import verification from the release tree:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 -c \
  "from wepppyo3.raster_characteristics import raster_characteristics_rust as rc; print(rc.__file__)"
```

Expected output path:

```text
/workdir/wepppyo3/release/linux/py312/wepppyo3/raster_characteristics/raster_characteristics_rust.so
```

`confirmed`: refreshed `raster_characteristics` SHA256:

| Shared object | SHA256 |
| --- | --- |
| `raster_characteristics/raster_characteristics_rust.so` | `a2dddb70c3c9670bad8c4103b64d455539896d5ea1be17a99d9c5adc88dccda6` |

### Targeted Refresh: `wepp_interchange` (PS-07 HBP release sync)

`confirmed`: `wepp_interchange` shared object was rebuilt from local source
commit `4de5350` at `2026-05-06T16:47:32Z` using:

```sh
cd /workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo build -p wepp_interchange_rust --release
```

`confirmed`: copied refreshed artifact:

```sh
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
```

`confirmed`: runtime verification from release tree includes PS-07 callable
surface with explicit pass-family routing:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 - <<'PY'
import inspect
from wepppyo3.wepp_interchange import wepp_interchange_rust as wr
print(inspect.signature(wr.hillslope_pass_to_columns))
PY
```

Expected signature:

```text
(pass_path, version_major, version_minor, cli_calendar_path=None, pass_family=None)
```

`confirmed`: PS-07 invalid process-name guard is active in the release artifact:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 - <<'PY'
from wepppyo3.wepp_interchange import hillslope_pass_to_columns
try:
    hillslope_pass_to_columns('/tmp/H0001.pass.hbp', 1, 95, pass_family='hbp')
except Exception as exc:
    print(type(exc).__name__)
    print(str(exc))
PY
```

Expected error text includes:

```text
invalid process HBP name; use H*.hbp (rejecting H*.pass.hbp and H*.pass.dat.hbp)
```

`confirmed`: refreshed `wepp_interchange` SHA256:

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `61537d79173aa8d3a49d1135774da745c5bce9eb9ce209935cd8af39b161a02c` |

### Targeted Refresh: `wepp_interchange` (WB-06 downstream compatibility)

`confirmed`: `wepp_interchange` shared object was rebuilt from local source
commit `df4b8a7` at `2026-05-04T16:21:27Z` using:

```sh
cd /workdir/wepppyo3
cargo build -p wepp_interchange_rust --release
```

`confirmed`: copied refreshed artifact:

```sh
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
```

`confirmed`: runtime verification from release tree:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 - <<'PY'
from wepppyo3.wepp_interchange import wepp_interchange_rust as wr
print(wr.__file__)
PY
```

`confirmed`: `hillslope_wat_to_columns` runtime checks passed for both enriched
layouts:

- with trailing `InterceptionStorage`,
- without `InterceptionStorage` (legacy enriched optional columns only).

`confirmed`: refreshed `wepp_interchange` SHA256:

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `3fe8dfd05ad248fa7a49b6f8810ed9bd1a06e8519bd163670df6f58428a0194a` |

### Targeted Refresh: `raster_characteristics` MUKEY geometry evidence

`confirmed`: the `raster_characteristics` release artifact was refreshed for
the additive `local_mukey_geometry` API on 2026-07-22. The API returns each
source MUKEY's local valid-candidate support independently from its
four-neighbor shared-edge count; it is a research-only input to the SSURGO
fallback scoring experiment.

```sh
cargo build -p raster_characteristics_rust --release
cp target/release/libraster_characteristics_rust.so \
  release/linux/py312/wepppyo3/raster_characteristics/raster_characteristics_rust.so
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 -c \
  "from wepppyo3.raster_characteristics import local_mukey_geometry; print(callable(local_mukey_geometry))"
```

`confirmed`: the targeted Rust crate tests and release-tree import check
passed. Refreshed shared-object SHA256:

| Shared object | SHA256 |
| --- | --- |
| `raster_characteristics/raster_characteristics_rust.so` | `4009ec7351ee640cb693dd8f35e5efbc43d36744cd344a1cc25c3b391f6b2095` |

### Targeted Refresh: `categorical_support_within_bounds`

`confirmed`: the `raster_characteristics` release artifact was refreshed from
source commit `10db015f8ce4` on 2026-07-22 for the additive generic
`categorical_support_within_bounds` API. It reads one raster window, excludes
requested category values, and returns deterministic category/pixel-support
pairs; the WEPPpy SSURGO wrapper filters those pairs to buildable MUKEYs.

```sh
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo build --release -p raster_characteristics_rust
cp target/release/libraster_characteristics_rust.so \
  release/linux/py312/wepppyo3/raster_characteristics/raster_characteristics_rust.so
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 -c \
  "from wepppyo3.raster_characteristics import categorical_support_within_bounds; print(callable(categorical_support_within_bounds))"
```

`confirmed`: the release-tree import check and targeted WEPPpy fixture test
passed. Refreshed shared-object SHA256:

| Shared object | SHA256 |
| --- | --- |
| `raster_characteristics/raster_characteristics_rust.so` | `a5df2ac0836087e1c54d8137afb39d8607b41465f126ecb648bab92441d2567e` |

### Targeted Refresh: annual LOSS hillslope area

`confirmed`: the `wepp_interchange` release artifact was rebuilt from source
commit `fc3e361` on 2026-07-27. The annual watershed LOSS parser accepts the
uniform historical 11-field hillslope layout and the corrected uniform
12-field layout. Historical rows receive a null `Hillslope Area`; corrected
rows preserve the emitted area in hectares. Mixed or other-width layouts fail
explicitly.

```sh
cargo fmt --check
cargo test -p wepp_interchange_rust
cargo build -p wepp_interchange_rust --release
cp target/release/libwepp_interchange_rust.so \
  release/linux/py312/wepppyo3/wepp_interchange/.wepp_interchange_rust.so.new
mv release/linux/py312/wepppyo3/wepp_interchange/.wepp_interchange_rust.so.new \
  release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 -c \
  "import wepppyo3.wepp_interchange.wepp_interchange_rust"
```

`confirmed`: Rust 1.92.0 built the Python 3.12 artifact. All 105 targeted Rust
tests passed. Five WEPPpyo3 native-writer tests and 95 targeted WEPPpy
interchange and consumer tests passed in the WEPPpy container against the
release-tree shared object. The standalone release-tree import also passed.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `faa9173665aee64e92ce077488121cc21b7a1cc06cb771b280df81c7862299f1` |

### Targeted Refresh: watershed SOIL OFE overflow recovery

`confirmed`: the `wepp_interchange` release artifact was rebuilt from source
commit `de575bc` on 2026-07-27. The watershed SOIL parser accepts current
widened numeric OFE fields and reconstructs historical `**` identifiers only
when daily identifiers are contiguous, overflow begins at 100, and every day
has the same complete layout.

Rust 1.92.0 built the Python 3.12 artifact. All 110 targeted Rust tests passed.
The release-tree import passed. The release artifact converted the synced
521,696-row `mdobre-foursquare-fovea` incident file and reconstructed exact
daily OFEs 1 through 238.

| Shared object | SHA256 |
| --- | --- |
| `wepp_interchange/wepp_interchange_rust.so` | `61db1daa36c7383f897e52e640e092b00490d04bab646b95e0b55ed608851777` |

### Prior Full Refresh Snapshot

`confirmed`: release tree refreshed from local source commit `34ab963842c8` at
`2026-04-29T03:47:15Z` using:

```sh
cd /workdir/wepppyo3
export PYO3_PYTHON=/usr/bin/python3.12
export PYTHON_SYS_EXECUTABLE=$PYO3_PYTHON
cargo build --release
```

`confirmed`: shared objects copied from `target/release/` to
`release/linux/py312/wepppyo3/` module paths.

`confirmed`: import verification succeeded from the release tree:

```sh
PYTHONPATH=/workdir/wepppyo3/release/linux/py312 python3.12 - <<'PY'
import wepppyo3.climate.cli_revision_rust
import wepppyo3.raster_characteristics.raster_characteristics_rust
import wepppyo3.roads_flowpath.roads_flowpath_rust
import wepppyo3.sbs_map.sbs_map_rust
import wepppyo3.swat_interchange.swat_interchange_rust
import wepppyo3.swat_utils.swat_utils_rust
import wepppyo3.watershed_abstraction.watershed_abstraction_rust
import wepppyo3.wepp_interchange.wepp_interchange_rust
import wepppyo3.wepp_viz.wepp_viz_rust
print("ok")
PY
```

`confirmed`: `sha256sum` for refreshed shared objects:

| Shared object | SHA256 |
| --- | --- |
| `climate/cli_revision_rust.so` | `7acca8329b28e321004395d8d6c9bd20848ab2e686391d4a93e767a60c51e02c` |
| `raster_characteristics/raster_characteristics_rust.so` | `84d249db1d8818756944f189a7116afd08b8789a4bf3887bb04b8983c506fcd2` |
| `roads_flowpath/roads_flowpath_rust.so` | `974e031ccdb2c7450bc1267f98dd6669d5a3f4bdd731ca2bdfa76374fcdfcd3d` |
| `sbs_map/sbs_map_rust.so` | `17a255f2f72dba49fa9d2d7c41125c82538227ac1b0eff1cf8cef0130fe4ea84` |
| `swat_interchange/swat_interchange_rust.so` | `0f7e69c6e79ae9b0d75976d47fbc674019e5d29ee931f50680fc291f2a57de9f` |
| `swat_utils/swat_utils_rust.so` | `2280b027bc97863ff51f33269efc3e08283f2a4be29185f10af8d4f414c44057` |
| `watershed_abstraction/watershed_abstraction_rust.so` | `fdfc13683d700a9456a517d30f4d2b359f8b8529598704aca686c11c2117dc80` |
| `wepp_interchange/wepp_interchange_rust.so` | `2ec361a47c278d1e9259393434ee225b4cf49d4852855d8c1c55fc3342a091a2` |
| `wepp_viz/wepp_viz_rust.so` | `a0e06b79c8ecd7b13616eecb1280e41543939d7114e1532f09bf95494160d301` |

## Required Pre-Deployment Checks

Before deploying a refreshed release tree, verify:

1. The target shared object was rebuilt from the intended source revision.
2. The shared object was copied to the matching Python package path.
3. `python3.12 -c "import wepppyo3.<module>"` succeeds in the target runtime.
4. Targeted module tests pass.
5. WEPPpy tests for the changed callsite pass when applicable.
6. `git diff --check` passes in this repo.

## Recommended Release Manifest Follow-Up

`hypothesis`: a generated manifest would reduce operator risk and make benchmark
or incident evidence easier to interpret.

A future package should add a checked or generated file such as:

```text
release/linux/py312/wepppyo3/release-manifest.json
```

Recommended fields:

- package version
- source repository URL
- source commit SHA
- build timestamp UTC
- Python version and ABI
- Rust compiler version
- Cargo target triple
- GDAL and PROJ versions
- build command
- per-shared-object SHA256 hash
- per-shared-object source crate
- builder host or CI job identifier, if available

Until that exists, claims about binary provenance should be labeled as
`inference` or `hypothesis` unless supported by separate deployment records.

## Targeted totalwatsed3 release refresh (2026-09-07)

`confirmed`: the wepp_interchange shared object was rebuilt with Python 3.12.3
and Rust 1.92.0, then copied to a sibling staging path and atomically renamed into
`release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so`.
The release __init__.py exports totalwatsed3_to_parquet. The paired WEPPpy startup
hash and required API inventory were updated together.

```sh
PYO3_PYTHON=/usr/bin/python3.12 cargo build --release -p wepp_interchange_rust
```

SHA-256: `bf21f5e5aea9a7c690b7f48926d74f8bb412269d4127b74a166a1e0ef598a354`.
Source base is 3123547e677eb113dd64c43024eda20a06505796 plus the
work-package changes recorded in this release commit. Exact source hashes, image identity and build details are
in [native-build.json](work-packages/20260907-totalwatsed3-native-producer-001/artifacts/native-build.json);
release/facade hashes are in [release-integration-manifest.json](work-packages/20260907-totalwatsed3-native-producer-001/artifacts/release-integration-manifest.json).

Installed release tests pass 89 cases. The real Forest Compose startup verified
the hash and all required APIs before running the native-only RQ stage under
12 GiB. See [workflow evidence](work-packages/20260907-totalwatsed3-native-producer-001/artifacts/forest-compose-integration.md).
The paired repositories and immutable common runtime image are published and
verified. See [publication receipt](work-packages/20260907-totalwatsed3-native-producer-001/artifacts/publication.json).
The pulled image passes 25 facade parity cases and the real RQ chain at 1.11 GiB
with no source-code mounts. No production rollout is claimed.

## Targeted hillslope water-balance refresh (2026-09-08)

`confirmed`: the py312 interchange module adds `hillslope_watbal_wepp_ids`
and `hillslope_watbal_to_parquet`. Built with
`PYO3_PYTHON=/usr/bin/python3.12 cargo build --release -p wepp_interchange_rust`,
then copied to a sibling temporary file and atomically renamed into the canonical
release tree. The paired WEPPpy startup pin and API inventory are updated.

Shared-object SHA-256:
`fe5b2c156b361181fe52004399a6ce131b3b43f92797ae744350d6e9f5713917`.
Source base: `21989c44fe941399f5e4f2d323614463e50809d5` plus this package's
tracked source changes. See the [release manifest](work-packages/20260908-hillslope-watbal-native-001/artifacts/release-integration-manifest.json)
for source hashes and publication status. Image publication and deployment are
outside this package's authorization.

## Targeted AshPost refresh (2026-09-08)
`confirmed`: the canonical py312 interchange extension exports
`ashpost_to_parquet`. Built with Python 3.12.3, Rust/Cargo 1.92.0 and
`PYO3_PYTHON=/usr/bin/python3.12 cargo build -p wepp_interchange_rust --release`,
then copied to a sibling temporary file and renamed into the release tree.
WEPPpy's required-symbol inventory and startup hash pin match.

Shared-object SHA-256:
`c6b746bb77be39d38321a365df1762fd8d88ce0522f3a51215d5bb8bfdddf248`.
Source base: `8fc2afa91775825a8f6901d63bc7a0d957bdf146` plus this package's
source changes. The [release manifest](work-packages/20260908-ashpost-native-001/artifacts/release-integration-manifest.json)
binds source and package hashes, toolchain, tested image and final publication
revisions. NumPy's scalar indirect sort semantics are ported for recurrence tie
parity; its BSD notice is included in the crate and deployable Python package.

The installed interchange suite passed 139 tests, Rust passed 98 library and
17 writer integration tests, and real Compose RQ acceptance completed both jobs
at 4.43 GiB peak with no OOM or restart. See the
[tracker](work-packages/20260908-ashpost-native-001/tracker.md) for final broad-suite
and remote-verification disposition. Registry image publication and deployment
remain outside this package; WEPPpy commits use `[skip ci]` to prevent the
master-push image workflow from publishing implicitly.

## Targeted project-cell area mean refresh (2026-09-09)

`confirmed`: raster_characteristics rebuilt from source commit
`125edc1565a37f629889278e3560b1a0af4b44d2` using Python 3.12 and
`PYO3_PYTHON=/usr/bin/python3.12 cargo build --release -p raster_characteristics_rust`.
The canonical release library was installed via sibling staging, chmod 0755,
and atomic rename. Package version is 2026.09.09. No other library changed.

SHA256: `587bb3371c282296291f233d6674d4bcad65f950d966f7cd71c0162cdb279b54`.
Release-tree real-raster tests pass 43 cases, including masks, grid errors,
missing-area defaults, signed cancellation and large finite values. The paired
WEPPpy package `20260909_kslast_area_weighted` records fresh Compose process
imports and full model acceptance; consult its release_manifest.json and
integration-verification.json for runtime evidence.

### Targeted refresh: required SBS native exporter (2026-09-10)

Development-only refresh from source `d6641abfe3a932826b0e161494c7eafd0ba4e8d8` with
`PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 cargo build -p sbs_map_rust --release`. Python 3.12, build GDAL 3.10.1, runtime GDAL 3.10.3.
Atomically replaced only `sbs_map/sbs_map_rust.so`; old SHA256 `17a255f2f72dba49fa9d2d7c41125c82538227ac1b0eff1cf8cef0130fe4ea84`,
final SHA256 `69119d84349a1e60d4290aa583c79419a0f22ecac416f3c26b60ada34a8eec45`. The final source delta filters nonfinite/fractional NoData metadata before integer conversion, preventing valid integer pixels from being masked by truncated metadata. Four Rust tests pass. The old deployed artifact exported
source NoData as unburned; current source preserves export NoData as 255.
Real Wallow output matches the prior Python export pixel-for-pixel, including
geometry and NoData; native export measured 0.57 seconds versus 54.09 seconds.
WEPPpy evidence: `docs/work-packages/20260910_sbs_native_upload/artifacts/`.
Service reload and final focused/browser gates are tracked there.

## SA-01 anisotropy refresh, 2026-10-12

Source base `bd63094` plus `wepp_interchange/src/soil_anisotropy.rs` and its
module export; WEPPpy contract ancestor `a94028e78`. Built with
`PYO3_PYTHON=/usr/bin/python3.12 cargo build --release -p wepp_interchange_rust`.
The affected shared object was copied to a same-directory temporary file and
atomically renamed; no other native module was refreshed.

SHA-256: `103f209676425ae2bcf7fbde0c31b6d7bbe9ca0a5779d766297a4af9cd92c633`.

All crate tests passed (107 unit and 17 integration); the actual forest Python 3.12 import returned
25/25/4 for 100/500/800 mm. Full forest preparation and browser receipts live in
WEPPpy package 20261012_soil_anisotropy. This is a forest build, not production
deployment evidence. Pair deployment with the corresponding WEPPpy feature
and its `docker/wepppyo3-interchange-preflight.py` SHA pin. Restart importing processes after the atomic refresh.

## Targeted PRISM temperature ordering refresh (2026-10-13)

`confirmed`: built climate source commit `d3e51c2badd2cb30a6bcb2e2f7a3881a8b3b908c` with
Python 3.12.3, Rust/Cargo 1.92.0 and
`PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 cargo build --release -p cli_revision_rust`.
Atomically refreshed only `climate/cli_revision_rust.so` using sibling staging
and mode 0755. SHA-256: `da1c323a7fa95f147b825a0fa38cfb006ef4f8319b489eb6f77ac7c4f49f7882`.
Previous SHA-256: `98988e98022d1bdf56865c044c544830c3d4d639a0e6279c9ac6c6c15e70118c`.

Crate tests pass 23; fresh WEPPcloud Compose processes import the release-tree
artifact and pass 80 focused Python tests. WEPPpy work package
`20261013_prism_temperature_ordering` retains exact import identity, 24-case
comparisons, generated/consumed climate hashes, real raster-backed project
validation, fresh WEPP outputs, timings, and broad-gate dispositions. The rule
also rejects unrepresentable diagnostic magnitudes before completing outputs.
This is development acceptance. No services were restarted and no production
deployment or existing project rebuild is implied. Pair rollout with the
corresponding WEPPpy Python writers; restart importing processes through the
existing deployment procedure when rollout is separately authorized.

## Hillslope local-water area correction (2026-10-20)

`confirmed`: refreshed only the interchange library from source base
`0515272453e36fe071c7812fb9d8ca2cf1642d08` plus the bounded hillslope summary
changes. [Build manifest](mofe-area-release-20261020.json) records source-file
and binary hashes, toolchain, build command, and release tests. The semantic
marker is `mofe-area-v1`; the Python facade must reject an obsolete writer when
rebuilding corrected summaries.

SHA-256: `669579b0e95bc035ce318b1ea49e288b10c20fcbf3e9e7e78739f46931a5be02`.
The canonical py312 library was replaced by sibling staging and atomic rename.
Rust passed 107 unit and 17 writer tests; release-library Python hillslope and
TotalWatSed controls passed 72 tests. WEPPpy package
`20261020_mofe_et_dp_area_weighting` records whole-project volume/area parity,
report/export/browser readbacks, cache migration, and performance receipts.
Pair the native commit with WEPPpy's startup pin and image source ref. Restart
importing services through the existing deployment procedure when rollout is
authorized. Development validation does not imply production deployment or
bulk regeneration of historical project caches.

## Physical MOFE water accounting refresh (2026-10-20)

`confirmed`: [build manifest](mofe-water-release-20261020.json) binds the
source files and py312 interchange artifact, SHA-256 `60b8da3c77aa8465e262b8978ac173ba681d14745de7aec74392db9308c5c5eb`.
The native suite passes 163 tests; the prior crate suite passed 107 unit and
17 writer tests. The semantic marker is `mofe-water-v2`; pair with WEPPpy's
physical-WAT report/daily/export/Ash consumers and startup hash/source pins.
Atomic sibling replacement refreshed only the development release tree.
No production rollout or historical regeneration is implied.

## Water output documentation metadata (2026-10-20)

Confirmed: WAT/PASS descriptive metadata now distinguishes local OFE area,
terminal physical runoff and threshold-filtered PASS delivery. Existing machine
unit labels remain unchanged; descriptions flag inherited sediment-fraction
label defects. No numerical behavior or API changes. Rebuilt py312 interchange
SHA-256 `1cb2cec6ecba762362d117982d448b397c900b9c3a1be742a0c3bbea16e3e62b`; 163 native Python tests passed.
See [release evidence](water-documentation-release-20261020.json). No production deployment.

## PRISM hillslope dew-point revision (2026-11-21)

Confirmed Linux py312 climate artifact SHA-256 `3c2bde80c363f6e216b4a14dc8365cb6cc165f13619937dc9c4f074dec7cc03a`. Built with Rust 1.92.0 and `PYO3_PYTHON=/usr/bin/python3.12 cargo build --locked --release -p cli_revision_rust` using the existing development workspace lockfile. The climate crate passed 23 tests. WEPPpy package `20261121_prism_native_dewpoint` records paired writer/NoDb tests. Consumers using the optional keyword require this extension. Existing positional callers remain compatible.

## PRISM analysis output retirement (2026-11-21)

Linux py312 climate artifact SHA-256 `813b8fe82de37d90860c768daac7dcf836f1ea03337820360006f760e3480e68`, rebuilt with `PYO3_PYTHON=/usr/bin/python3.12 cargo build --locked --release -p cli_revision_rust`. The daily revision writes the CLI and validates the opt-in dew-point floor. The separate CSV and temperature-ordering file were retired. The 23 crate tests passed. A local replay of diagonal-intersection hillslope 142702 produced only the CLI, byte-identical to the original over 16,436 days.

## Large-watershed interchange, 2026-11-22

Built the Linux py312 interchange extension from the task worktree with the existing workspace lockfile and `PYO3_PYTHON=/usr/bin/python3.12 cargo build --locked --release -p wepp_interchange_rust`. SHA-256 is `1769c18b5fb0454026d3ea6dee7192f082a3eabf41f0b33d710af891458443fd`. The WEPPpy work package 20261122_interchange_row_groups records generated PASS and daily output comparisons and the paired startup pin.

### Final release built from the shipped slope implementation

The preceding `1769c18b` build was superseded before integration. Native source commit `5e3540f` included candidate-only MOFE endpoint behavior absent from the deployed binary. The broad WEPPpy slope artifact regression detected an endpoint gradient of 0.7 where the released behavior gives 0.1. The candidate source remains available for its own work package.

Build the shipped interchange extension from exact source `250243df5b40d72266247fa9308334b80bd93c26` on branch `fix/interchange-row-groups-release-source`. That commit applies the interchange change to the prior released crate at `4d4c075`. Use the workspace lockfile and release command above, then install the result by sibling temporary file and rename. The paired py312 extension SHA-256 is `9c16555afa70595c3a4031eb8bab94a1cdc6a7ea23637f40aff6120ab83520f9`. The other py312 modules retain their existing releases.

The Gregorian HBP update rebuilds only the Linux CPython 3.12 WEPP interchange extension. Build it using the pinned interpreter and atomic refresh command above. The physical-day behavior applies to shards labeled `wepp-gregorian-v1`.

### Multiple climate reference qualification, 2026-12-04

Source commit `977cd15174b55dd31928ed82b5f40f418133b216` reserves a whitespace separator between every daily field in PRISM revision and precipitation scaling. Built the Linux py312 climate extension with Rust 1.92.0 and `PYO3_PYTHON=/usr/bin/python3.12 cargo build --locked --release -p cli_revision_rust`. The workspace lock was generated locally from the existing package manifests. The climate extension SHA-256 is `45e8071962a54e11cfdd397c129fb4830964da69335bc313de24a1fca43d8212`. All 24 crate tests passed. The Python probe reads 6000 and 60000 mm as separate precipitation fields and retains the original year. This qualifies serialization, independent of the scientific plausibility of those storms.

## Daily hillslope chemistry, 2026-12-03

The Linux CPython 3.12 interchange extension adds `hillslope_chemistry_to_parquet`
to the Gregorian HBP release at `4b2828d46`. Build with
`PYO3_PYTHON=/usr/bin/python3.12 cargo build --locked --offline --release -p wepp_interchange_rust`
using the same workspace lock as the Gregorian release. The resulting shared
object has SHA-256 `94da623c1a9747a73606f1cccd05de2ab5cc41dffca50327ecd63bbe86833164`.

## Palouse surface conductivity, 2026-12-06

The Linux CPython 3.12 interchange extension exposes `palouse_surface_conductivity` with the shipped daily chemistry and Gregorian HBP functions. Source revision `3bab7006abfeba0f3a90d5a38e72a8e0e71946e6` applies the Palouse kernel to the deployed daily chemistry revision `44dbe7e7204a626cfacbda6f427d4b8f71e0410e`. The package imports the new symbol directly so an incomplete extension fails at import. The extension SHA-256 is `b3ec18bc8f961b43b06bdc14f9dc76d28553f841bb8550005a6cf0c60160caf4`.

A clean-target offline build reproduced the qualified object byte for byte on Forest with rustc/cargo 1.92.0, CPython 3.12.3 and the [build lock](palouse-conductivity-build.lock). From a fresh source checkout with Peridot available as the workspace's sibling dependency, copy this lock to `Cargo.lock`, then run:

```bash
PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12 \
  cargo build --locked --offline --release -p wepp_interchange_rust
sha256sum target/release/libwepp_interchange_rust.so
```

All 117 Rust library tests and all 189 native interchange Python tests passed. The WEPPpy preflight, daily chemistry and Palouse soil test selection passed 18 tests in the Forest batch worker image. Running WEPPpy's soil preparation with the packaged candidate at the worker UID/GID produced 1.91469 mm/h (conventional) and 17.15734 mm/h (mulch) from the same 32.4 mm/h surveyed topsoil. Every horizon below the 200 mm treatment boundary retained its conductivity.

## Hillslope pass minor-1 reporting, 2026-12-10

Confirmed on Linux CPython 3.12.3 with Rust 1.92.0. The packaged interchange
extension incorporates the decoder at `6bbb4c90d7e5379de2b00a756592f4f14dd04030`.
Its SHA-256 is `99aab19b5c86d0407fa1e88460ef24e0bb9a1bcccbaa57bf213dc2bf8b2d28d4`.
Rebuild with the same lock and offline release command as the Palouse package
above. The Rust crate passed 118 library and 19 integration tests. All 189
native interchange Python tests passed with the packaged extension.

The Forest writer at `e12cd62bd` generated paired binary and ASCII files in
the two cases of `tests/test_hbp_return_components.py`. The prior package
rejected both binary files with `unsupported schema minor`. With the refreshed
package on the Python path, WEPPpy's `run_wepp_hillslope_pass_interchange`
wrote 3,288 physical days for late return flow and 1,095 for mixed runoff.
The schema, dates, event types and hillslope IDs matched the ASCII conversions.
Duration, runoff depth, runoff volume and peak flow agreed within the text
precision (relative tolerance 0.00006, absolute tolerance 0.00000001).
The same entry point exported all 14,245 physical days from the 1986-2024
Palouse minor-0 shard. The public pass table retains its aggregate columns.

### Hangman AgFields mixed HBP minor versions

The Linux py312 interchange SHA-256 is
`eb5589348303e39d99b8095ac68951c56d1cdca74023ba1408abc80c450d0523`.
The native routing combiner accepts supported minor versions in a common major.
The Hangman 2.0 field and 2.1 background shards produced 2.0 at zero background
share and 2.1 at 40% background share in both orders and both Kcb scenarios.

## Hourly HBP reporting with AgFields routing, 2026-12-15

Confirmed on Linux with CPython 3.12.3 and Rust 1.92.0. This release combines
the reporting decoder from `488137c9cddbb083dac624e534958c847f7adb23` with
the AgFields routing package from `3d17a9df643a32a7fe08e0a2244465fa5c320479`.
The packaged wepp_interchange_rust.so SHA-256 is
`0803db0fbea346792760eff535a1912010027d3f17c4739f41598874c49133ba`.
Use the [build lock](palouse-conductivity-build.lock) as Cargo.lock in a
fresh checkout with Peridot available as a sibling.

```bash
export PYO3_PYTHON=/usr/bin/python3.12 PYTHON_SYS_EXECUTABLE=/usr/bin/python3.12
cargo build --locked --offline --release -p wepp_interchange_rust
sha256sum target/release/libwepp_interchange_rust.so
cargo test --locked --offline -p wepp_interchange_rust
PYTHONPATH="$PWD/release/linux/py312" python3.12 -m pytest -q tests/wepp_interchange
```

The Rust crate passed 122 library and 19 integration tests. All 189 Python
interchange tests passed with the packaged library. On WEPPpy `1130b8bef`,
the previous package rejected the hourly Forest H1 input with
`unsupported state representation`. The updated package converted all 14
Forest and Rust files in the Forest hourly-event reporting log to Snappy
Parquet with matching physical days, runoff totals and deposition ranges.
The [paired regression](../wepp_interchange/tests/fixtures/hourly-reporting/README.md)
checks the two profiles on the same 1,095 dates. The weighted AgFields
writer continues to support daily and source-component inputs. It rejects
hourly events because its output cannot preserve their hourly series.

## Forest Parquet and HBP 2.2 daily reporting, 2026-12-18

`confirmed` - Only the Linux CPython 3.12 WEPP interchange shared object
was refreshed from source `9502bcd925e4de69dce7b3fc6a4a4411dc2f018c`.
The build, stage and atomic package copy share SHA-256
`6c12fb0679f34551933e45ef4fcc94258deaad5f2da725f652f6feb7c3e7f023`.
The [receipt and reproduction commands](work-packages/20261218-forest-native-compatibility-001/artifacts/receipt.md)
cover the [build lock](work-packages/20261218-forest-native-compatibility-001/artifacts/build.lock),
host and worker image tests, and deliberate AgFields routing rejection.
WEPPpy startup still requires the previous hash. Pair the vendored revision
and startup pin before deployment qualification.

## HBP 2.3 interval panels, 2026-12-19

`confirmed` - The Linux x86-64 CPython 3.12 interchange library was built from
`316487c1fb0971e1bd8649450cd581a84c3c188c` with Rust 1.92.0 and CPython 3.12.3.
The staged library, a clean rebuild and the packaged file share SHA-256
`e0f31c94583ab0cbae81f3c3f13e004b8834843716c92310f8fd4a93afc18cc0`.
No other binary changed. Use the [December 18 lock](work-packages/20261218-forest-native-compatibility-001/artifacts/build.lock)
as Cargo.lock in a clean source tree with the sibling peridot checkout.

```sh
PYO3_PYTHON=/workdir/wepppy/.venv/bin/python cargo build --release --locked --offline -p wepp_interchange_rust
cargo test --locked --offline -p wepp_interchange_rust
PYTHONPATH="$PWD/release/linux/py312:/workdir/wepppy" /workdir/wepppy/.venv/bin/python -B -m pytest -q tests/wepp_interchange
```

All 132 library, 20 integration and 200 packaged Python tests passed.
The paired WEPP Forest Rust qualification compared 10,590 historical rows,
365 dry control rows and 8,034 panel rows across both public readers and
WEPPpy. The [interval fixtures](../wepp_interchange/tests/fixtures/hourly-reporting/README.md#interval-panels)
cover the unchanged daily reporting schema. Weighted AgFields composition
rejects both interval versions. Regenerate prototype files before use.

## Forest continental soil catalog, 2026-12-30

Confirmed for R11 isolated development. Source `1dfd34937f70ca5393ba573c2532604b01d0bb6f`
produced Linux CPython 3.12 `forest_soils.so` with SHA-256
`34b02781be9bc9ba48e2bb98860b3ff21d548f7ef8d465e47858754d9a91f583`.
The package matches the RS5 artifact byte for byte. The original API 2
constructor remains available. The paired job uses
`SurveyCatalog.continental()` and checks policy `rock-mineral-v2`.
Keep the former R10 package at `105c6e0` with its original application.

```sh
export PYO3_PYTHON=/workdir/wepppy/.venv/bin/python
cargo build --release --locked --offline -p forest_soils --features extension-module
cmp target/release/libforest_soils.so release/linux/py312/wepppyo3/forest_soils.so
cargo test --locked --offline -p forest_soils
PYTHONPATH=$PWD/release/linux/py312 "$PYO3_PYTHON" -B -m pytest -q tests/forest_soils
```
