# Work Packages

Work packages are execution-ready refactor plans for `wepppyo3`.
Each package is a dated directory under `docs/work-packages/` with scoped
prompts, evidence artifacts, and disposition notes.

## Directory naming
`YYYYMMDD-<short-slug>-001/`

## Required files
- `package.md` - objective, scope, dependencies, intended write set, and gates.
- `prompts/` - active and archived execution prompts.
- `artifacts/` - evidence, gate results, review notes, and disposition.

## Evidence labels
All evidence artifacts must separate:
- `Static:` file and code inspection evidence.
- `Ran:` executed command evidence.

## Package index
- [Forest native compatibility](20261218-forest-native-compatibility-001/package.md) - completed, WEPPpy pin pending
- `20260908-ashpost-native-001/`
  - Status: `completed`
  - Purpose: bound per-hillslope ash-model scheduling and replace
    whole-watershed pandas AshPost with required native streaming aggregation,
    validated on both ash models and OR-202 under the 12 GiB worker cap.
- `20260908-hillslope-watbal-native-001/`
  - Status: `completed`
  - Purpose: replace WEPPpy's full-table pandas hillslope water-balance producer
    with required bounded native processing and repair batch finalizer receipt
    NoDb contention, validated through the 12 GiB Forest Compose worker path.
- `20260907-totalwatsed3-native-producer-001/`
  - Status: `completed`
  - Purpose: replace WEPPpy's Python/DuckDB `totalwatsed3` producer with a
    required, bounded-memory `wepppyo3.wepp_interchange` implementation and
    prove parity and performance on Forest/HPC fixtures.
- `20260524-arrow01-migrate-arrow2-to-arrow-rs-001/`
  - Status: `completed`
  - Purpose: migrate `wepppyo3` from deprecated `arrow2`/`parquet2` to
    maintained Apache `arrow-rs` + `parquet` crates while preserving
    WEPPpy-facing schemas, metadata, and Python-callable behavior.
