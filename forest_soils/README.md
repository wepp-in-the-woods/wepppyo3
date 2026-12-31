# Forest soil values

API 1 for WEPPpy ships in the Linux Python 3.12 package.
Build and check locally with Python 3.12 available.

~~~sh
cargo test -p forest_soils
cargo clippy -p forest_soils --all-targets -- -D warnings
cargo build -p forest_soils --release --features extension-module
~~~

For development, expose target/release/libforest_soils.so as wepppyo3/forest_soils.so in a
private test copy of the Python package. Import wepppyo3.forest_soils and
verify API_VERSION equals 1. Both functions take and return JSON strings
containing ordered lists of [key, value] pairs. Use unique, nonempty string
keys. PyO3 releases the GIL. Errors fail the batch before publication.

- derive takes each map unit's ranked components, each a list of chorizon
  dictionaries in cumulative depth order. It returns the first usable
  component index, mask, derived rows, restrictive layer and retained count.
  A null result defers to WEPPpy's urban, water or donor policy.
  Confirmed capability `ROSETTA_PTF_VERSION = "0.1.0"` means one call
  resolves missing conductivity and missing or invalid water contents on
  usable horizons before selecting restrictions. H2 takes texture percent.
  H3 also takes measured bulk density in g/cm3. Derived density never selects
  H3. Keep each available value unless the combined retention pair fails
  0 <= wp <= fc <= 1, in which case replace both. Divide predicted Ks in
  cm/day by 8.64. Invalid model inputs fail the batch with the map unit key.
  API 1 keeps needs_estimate false and accepts explicit legacy estimates
  (fc and wp fractions, ks in cm/day). New callers omit them.
  Survey conductivity stays in micrometers per second. Compatibility
  retention uses the capped dry rock mass adjustment of SSURGO V7778.
- inspect accepts source (generated V7778 text) and capacity (the selected
  reader's horizon limit). It returns named base values for
  wepp-forest-soil-v1. The caller attaches identity and specialization.
  Never import a derived export as an untreated profile.

Confirmed by Rust tests and local WEPPpy integration with the Cedar and
Blackwood source caches. See the consumer package 20261226_forest_rs_soils
for commands, measurements and limits. Source equivalence does not establish
whole-soil volumetric retention or predictive performance.


## Model dependency

The [rosetta-ptf crate](https://crates.io/crates/rosetta-ptf/0.1.0)
supplies the trained networks missing from the survey kernel. It replaces
the Python callback and DuckDB read. Build with Rust 1.88 or later.
The Linux extension includes the embedded models. Its package carries
the [Rosetta notice and GPL terms](../release/linux/py312/wepppyo3/rosetta-ptf-LICENSE).
The crate source and weights are in the pinned Cargo source distribution.

## R7 scoped survey builder

Retain API 1 for existing projects. Add a separate SURVEY_API_VERSION 2 for
the frozen forest-survey-v1 release. Qualify source classification, donor
order, direct and service parity, physical validation and national exceptions
against Forest-RS 4af937c4, docs/work-packages/20261229_rock_outcrop/r6.
The caller owns acquisition and publication. Do not refresh release binaries.

Confirmed locally on 29 December 2026 with the Python 3.12 extension.
`SurveyCatalog.add` takes newline-separated normalized table objects from
the validated projection, one or more complete map units per object.
Populate from the full verified release before calling `freeze`. Discard
the catalog on any load failure. Verify the returned unit count against
the release manifest. Reuse the frozen catalog across all partitions.
`derive` accepts the same table format and returns a JSON object keyed
by MUKEY. Do not publish a profile with status `review`. Each component
retains source keys, contact, issues, completion and estimate evidence.
Only actual Series components can match by series. A common higher
taxonomic label is insufficient. The survey and national center paths
always require review.

Run `cargo test -p forest_soils` and
`cargo clippy -p forest_soils -- -D warnings`. Build with
`cargo build --release -p forest_soils --features extension-module`.
Use an isolated copy of target/release/libforest_soils.so for the Forest
RS4 replay. Existing derive and inspect callers retain API_VERSION 1.
SURVEY_API_VERSION 2 identifies the additional entry point. Neither
deployment nor scientific suitability follows from the API tests.

### Offline continental inventory, 30 December 2026

`SurveyCatalog.continental()` selects `rock-mineral-v2`. Check
`catalog.policy` before loading the complete October 2026 release and
binding the catalog to the native library digest. The original constructor
retains `rock-mineral-v1`. Neither the installed extension nor the paired
Builder changes as part of this source experiment.

The v2 resolver classifies each component before field completion. Keep
`bedrock_pct`, `rubble_pct`, `unidentified_pct` and effective `rock_pct`
separate. The last is the D0 area, including a provisional half of exposed
rubble. Surface evidence never goes to Rosetta. A positive buried contact
bounds the mineral profile. A missing contact K uses an audited 0.10 mm/h
assumption. Explicit zero K survives. A measured share of zero contributes
nothing. Unquantified exposure with no residual uses one reporting increment
before normalization. Inspect the original rows and effective shares.

`status=candidate` denotes a completed input. `confidence=review` retains
scientific review flags. Keep the component log and any replacement
profile identity with the decision. Only call `unmapped()` on a frozen
catalog for a known area without a survey key. Never turn a lookup or
validation failure into unmapped land. The October national center is
required. A different release needs its own qualified center.

**Confirmed** by the focused Rust tests and offline national replay with
the WEPPpy staging adapter. **Hypothesis** that representing armor this
way improves sediment estimates remains open for regional evaluation.
