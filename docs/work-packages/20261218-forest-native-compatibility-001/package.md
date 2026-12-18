# Forest native compatibility

**Native work completed. WEPPpy integration pending.** Qualify daily HBP reporting and read original Forest revision 5
Parquet through the shared Linux CPython 3.12 extension. See the
[execution request](prompts/execution.md).

## Scope and gates

Start at origin/main 4a38afac97ee30eb520f355d636bd4a6e5840442 on
`fix/forest-native-compatibility`. Change wepp_interchange, focused tests,
its canonical py312 shared object, this package, index, module registry
and release provenance. Keep Forest and WEPPpy read-only. No deployment.

Require exact native and WEPPpy full and subset fields on 58 retained files,
independent numerical checks on original data and fresh Grand Lake, daily
HBP with routing rejection, legacy writer and reader regressions, Rust and
Python suites, staged and packaged identities, startup digest controls
and a separate worker disposition.

## Evidence

Static: `confirmed` the parent catalog drops decoder errors. The parent
source already admits interval reporting and rejects weighted routing.

Ran: `confirmed` the original package matched 0/58 full and 58/58 refresh.
Both the original package and clean source build returned 58 entries without fields.
The parent passed daily HBP but could not decode the new column orders.
The staged build passed all 58 full and refresh schemas, 22 fresh files,
130 Rust library and 20 integration tests and 194 Python tests. Use the
[build resolution](artifacts/build.lock) as Cargo.lock. The [release receipt](artifacts/receipt.md) records the same passing
packaged results, worker image checks and exact handoff. The unmodified
startup preflight rejects this digest. Next, pair the vendored commit and
expected hash in WEPPpy, then resume Forest release qualification against
the rebuilt image. No model release or deployment is approved here.

## Reader decision

Static: `confirmed` Arrow 53.4.1 and the two SWAT crates share a workspace.
Parquet 53.4.1 format.rs only accepts ColumnOrder tag 1. Arrow 57.3.3
skips unknown sort orders and retains type-defined output. Arrow 60.2.0
writes tag 2 for floating columns. Either upgrade requires Chrono at
least 0.4.40, incompatible with Arrow 53.4.1. Parquet 60 also needs a
newer zstd-sys. Leave SWAT and the writer unchanged. Keep the default
compression features and PyO3 extension-module ABI.

Ran: `confirmed` isolated Cargo resolution failed on Chrono for 57.3.3
and zstd-sys for 60.2.0. A scratch three-manifest 57.3.3 trial resolved
and required WEPP writer and encoding API changes. No other crate changed
here. The sole resolution delta from the clean build is a direct edge to
Thrift 0.17.0 already used by Parquet, with default features disabled.

The shared reader decodes the outer footer and both union tags in one
pass. Arrow 53 decodes the nested structures, Arrow schema and data pages.
Tag 2 has no corresponding Arrow 53 sort order. Preserve its location
and mark sorting undefined. Skip the constant-geometry statistics shortcut
when the order is unknown. Never use a second reader on failure. Remove
this adapter at a coordinated Arrow upgrade after checking old readers.

Static: `confirmed` WEPPpy wraps native exceptions at whole-operation
scope and keeps the returned catalog dictionaries. A failed Parquet entry
carries `schema_error` with the relative path and cause and omits `schema`.
A file lost between discovery and stat has no entry and emits a diagnostic
on stderr. Successful empty tables retain fields. The directory refresh
is WEPPpy's own PyArrow path. No caller changes are needed for valid files.
