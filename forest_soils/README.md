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
