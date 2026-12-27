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
  A null result defers to WEPPpy's urban, water or donor policy. Where
  needs_estimate is true, supply that row's estimate with Rosetta fc and wp
  as fractions and ks in cm/day, then repeat the affected map units.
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
