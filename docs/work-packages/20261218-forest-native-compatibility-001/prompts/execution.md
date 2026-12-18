# Execute the wepppyo3 compatibility work package for WEPP-Forest Rust

Own the native compatibility work end to end. Reproduce the failures on original Forest outputs, repair the shared reader, qualify HBP 2.2 daily reporting, rebuild the canonical Linux CPython 3.12 wepp_interchange extension, and verify the packaged artifact through actual WEPPpy consumers. Deliver tested code, a targeted binary refresh, provenance and a reproducible disposition. A plan, source-only fix or scratch import alone is incomplete.

## Workspace and delivery

- Work in wepppyo3. The existing /home/workdir/wepppyo3 checkout has an old local main and unrelated edits including calendar.rs and hill_hbp.rs. Preserve it. Read the current remote AGENTS.md and docs/work-packages/README.md before edits. This execution request calls for a dedicated task branch fix/forest-native-compatibility and isolated worktree /home/workdir/wepppyo3-forest-compatibility from freshly fetched origin/main. Check for existing work before creating anything. Do not switch, reset, clean or build into the shared checkout.
- Confirm remote HEAD. The reviewed wepppyo3 main is 4a38afac97ee30eb520f355d636bd4a6e5840442. If it advanced, inspect intervening changes and record the actual parent. Use the repository's standing commit and upstream-push rules on the task branch only. Verify the remote task SHA after each completed push. No force push, direct main update, PR, merge, deployment, installed-package replacement or service restart is requested.
- Follow README.md, docs/module-registry.md, docs/architecture-and-boundaries.md, docs/release-provenance.md and docs/claim-discipline.md. Create docs/work-packages/20261218-forest-native-compatibility-001/ with package.md, prompts/ and artifacts/ per the index. Keep the objective, intended write set, evidence, gates, decisions and next action current. Separate static and executed evidence and use the repository's claim labels. Keep raw decks, scratch builds and large outputs outside Git.
- Scope production changes to the wepp_interchange crate and its targeted py312 package, associated tests, build provenance and documentation. Use WEPPpy and Forest as read-only reference repositories. Leave unrelated extensions, models, scientific definitions, Fortran workflows, NoDb, RQ and UI untouched. Do not change Forest's writer to avoid the reader problem.

## Evidence and reproduction

1. Read /home/workdir/wepp-forest-rs-native-reporting/docs/work-packages/20261218_native_reporting/{package.md,methods.md,consumers.py} and docs/run-files/v1/{reporting,batch,water-quality}.md. The branch tree matches Forest main b297c802c21e1fdabd7e9a3e4c1073698e6338ee (PR #19). The measured release-mode executable SHA-256 is fcb0375e8d2628e4f5c18d3904d2072927587b9e784cd29c1f05c37f4b28c090. Verify identity before use or rebuild the pinned source in scratch. Check the Forest license and fixture provenance before retaining minimal test data.
2. Read the WEPPpy plan at /home/workdir/wepppy-forest-rs-plan, commit 8e219dd16cacfe284026b2d828b03a29dce4755c. Under docs/work-packages/20261217_wepp_forest_rs/artifacts/ use 20261217_contract_decision.md sections R7 and R9 and readiness.md sections Results, Embedded schema probe and Repeat the local probes. Inspect the actual query_engine.activate full and subset catalog paths and docker/wepppyo3-interchange-preflight.py. Prefer the revision 5 outputs for acceptance.
3. Distinguish three builds in separate fresh processes. Compare the original packaged extension, clean parent source build and final packaged candidate. The reviewed release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so SHA-256 is 0803db0fbea346792760eff535a1912010027d3f17c4739f41598874c49133ba on both fd01cc0 and 4a38afa. That binary predates the merged HBP 2.2 source work. Record actual Python ABI, resolved module paths, hashes and exact dependency versions for each probe. Do not let a stale local import stand in for the intended package.
4. The retained original Forest cases are /tmp/nr5/final/timing/examples/run-files, /tmp/nr5/final/subsets, /tmp/nr5/final/inline and /tmp/nr5/dry. Verify the inventory, work from private byte-identical copies and regenerate from the Forest methods if needed. These have 23, 16, 10 and 9 Parquet files respectively. The historical full scan matched 0/58 field lists, while directory refresh matched 58/58. Reproduce both paths on original bytes. Also generate a fresh connected Grand Lake case with the pinned Forest executable. Hash inputs before and after. No PyArrow rewrites, alternate Python reader, metadata stripping, reserialization or silent fallback can satisfy acceptance.

## 1. Repair shared Parquet compatibility

Trace wepp_interchange/src/catalog.rs, the Python bindings and each affected native Parquet reader. The pinned crate uses Arrow and Parquet 53.4.1. Forest's measured Parquet 60.2.0 writer can emit Thrift ColumnOrder tag 2 (IEEE_754_TOTAL_ORDER) on floating-point columns. The old decoder reports an unknown variant, while read_parquet_schema currently erases errors with .ok()?. Confirm with a small parent-failing regression using actual writer output. Cover a legacy TYPEORDER file and a mixed-type current file in addition to real Forest decks.

Choose the smallest maintainable fix that reads all supported original files. Evaluate compatible upstream Arrow/Parquet versions as a coherent set. Inspect workspace constraints, supported Rust toolchain, PyO3 ABI, existing writer contracts, feature flags, performance and dependency precedent. Avoid a catalog-only bypass. Record resolved versions and build reproducibility, including the Cargo resolution if the workspace lockfile is ignored. Check effects on files written by wepppyo3, including older Fortran consumers. Do not silently broaden unrelated dependencies.

Preserve catalog ordering, file discovery and exclusions, path containment, refresh records, symlink handling, GIL release and the public Python shape. Return exact ordered names, PyArrow-compatible type strings, units and descriptions. Verify Date32 renders as date32[day] and cover all observed types, nullable columns, dynamic WQ v2 fields and empty tables. Do not invent physical units for identifiers. Preserve existing field meanings.

Make real open and decode failures observable with file context and the underlying cause. Check the existing Python error contract before choosing propagation or per-entry diagnostics. A malformed or unreadable dataset must be distinguishable from a valid dataset with no rows. Prevent a successful-looking empty schema for a failed read. Preserve unrelated valid entries and existing caller availability where the contract allows. Cover malformed, truncated and missing or disappearing files. If a caller change is necessary, provide an exact handoff and keep that qualification open.

## 2. Qualify the HBP 2.2 implementation already on main

Review 4a38afa, wepp_interchange/src/{hill_hbp,hill_hbp_routing,calendar}.rs and wepp_interchange/tests/fixtures/hourly-reporting/README.md. Reuse merged source first. Reproduce the packaged unsupported-minor failure and show what the clean source already fixes.

- Exercise hillslope_pass_to_columns, hillslope_pass_files_to_parquet and the relevant header and routing entry points on true Forest HBP 2.2. Compare decoded physical dates, counts, runoff and lateral volumes, sediment, groundwater and deep seepage with independent fixed controls or direct native output. Verify the day 59/60 pulse, calendar padding, leap day, midnight, dry records, class sums and payload alignment. Include truncated and inconsistent intervals and unsupported layouts.
- Retain existing HBP 2.0, hourly 2.1, SRC3 and supported legacy behavior. Preserve the deliberate rejection of lossy weighted 2.2 composition, including dry shards. Check the exact ag_fields_hbp_header contract separately from daily report admission. Never coarsen, drop or fabricate interval information to admit unsupported routing. No new routing semantics are requested.
- Keep HBP reporting qualification distinct from the Parquet catalog check. Verify both on the shipped candidate.

## 3. Regression tests and targeted CPython 3.12 refresh

Add focused automated tests that fail for the original defect and cover the preceding contracts. Run the existing wepp_interchange Rust and Python suites, including catalog refresh, GIL, native writers, WAT/annual balance, TotalWatSed3, chemistry, weighted PASS, AgFields, Roads and AshPost. Test actual native Fortran-produced or retained legacy fixtures alongside Forest. If a shared dependency affects other crates, extend validation to those consumers. Compare unexpected failures with a clean parent.

Use the documented targeted flow, checking the host interpreter and library dependencies first. For example, from the isolated worktree in Bash

    export PYO3_PYTHON=/usr/bin/python3.12
    export PYTHON_SYS_EXECUTABLE="$PYO3_PYTHON"
    cargo fmt -p wepp_interchange_rust -- --check
    cargo test -p wepp_interchange_rust
    cargo build --release -p wepp_interchange_rust

Test the staged candidate first. This task explicitly includes refreshing only release/linux/py312/wepppyo3/wepp_interchange/wepp_interchange_rust.so from target/release/libwepp_interchange_rust.so. Follow the README same-directory temporary copy and atomic rename procedure in this worktree. Never overwrite a mapped shared object in place. Verify source and staged binary digests, import and available symbols in fresh CPython 3.12 processes, dynamic linkage and absence of unintended runtime paths. Confirm no unrelated artifacts changed. Record source and build identities, input hashes, compiler, Python ABI, dependency versions, commands and binary digest in a release receipt. Update docs/release-provenance.md and docs/module-registry.md.

## 4. Acceptance against the packaged extension

Run from a clean shell in the task worktree. Adjust paths only to match the pinned private replay layout and verify each actual import. The WEPPpy virtualenv supplies test dependencies. Check its Python minor before use.

    set -eu
    py=/home/workdir/wepppy/.venv/bin/python
    plan=/home/workdir/wepppy-forest-rs-plan
    forest=/home/workdir/wepp-forest-rs-native-reporting
    pkg="$forest/docs/work-packages/20261218_native_reporting"
    export WEPPPYO3_INTERCHANGE_RELEASE_ROOT="$PWD/release/linux/py312"
    export PYTHONPATH="$WEPPPYO3_INTERCHANGE_RELEASE_ROOT:$plan"
    "$py" -B -c 'import sys, wepppyo3.wepp_interchange as w; print(sys.version, w.__file__)'
    "$py" -B -m pytest -q tests/wepp_interchange
    preflight_rc=0
    "$py" -B "$plan/docker/wepppyo3-interchange-preflight.py" || preflight_rc=$?
    echo "Original WEPPpy preflight exit $preflight_rc"

The pinned WEPPpy startup preflight requires the original 0803db0f... digest. Run it against both the original package and the refreshed candidate and capture stderr. Expect the original to pass and the new artifact to fail on its digest after the API and origin checks. Investigate any other failure. Keep the production check intact. In a separate scratch copy of the preflight, change only the expected hash to the independently recorded candidate build digest and verify success and rejection of a mismatched package. Continue all consumer tests. Record the exact paired WEPPpy changes needed in docker/wepppyo3-interchange-preflight.py, tests/docker/unit/test_wepppyo3_interchange_startup_contract.py, docker/README.md and any vendored dependency pin. The scratch check cannot qualify deployment. Leave updating the actual WEPPpy pin to the integration owner.

Set CASES to the private copy of /tmp/nr5 or its equivalent. Run the unmodified Forest consumer check from the verified checkout.

    "$py" -B "$pkg/consumers.py" "$CASES/final/timing/examples/run-files" "$CASES/final/subsets" "$CASES/final/inline" "$CASES/dry"

- Require 58/58 exact field-list matches for both full catalog and directory refresh on the retained inventory. Verify the native catalog_scan API and the actual WEPPpy builders against PyArrow, including all 32 H.wat fields. Independently verify row counts and real value queries in DuckDB, plus the pinned WaTAR daily WAT reader and unchanged native summary. Read back original annual, WQ, watershed, standalone, inline and subset products.
- Exercise hillslope_watbal_wepp_ids, hillslope_watbal_to_parquet and the existing wepppyo3 TotalWatSed3 reader on private untouched copies of Forest source tables. Use isolated destinations and keep canonical Rust summaries intact. Verify the 365-day Grand Lake case, both partial water years and the multi-OFE case against independent arithmetic. Preserve documented groundwater and PASS versus physical WAT distinctions. These are compatibility checks. Forest retains ownership of its own native reports.
- Check the packaged extension in the intended worker environment when available without changing installed packages or live services. Keep host-only passes and worker qualification separate. Record blockers and any unresolved deployment prerequisites. Never report release readiness based on an import alone.

## Handoff

Review the diff and git diff --check. Retain minimal reproducible fixtures, original input hashes, before/after matrices, exact commands and pass/failure counts. Give separate dispositions for full and subset catalogs, original Parquet readers, HBP daily reporting, deliberate weighted-routing rejection, Fortran regressions, packaged import and worker readiness. State any remaining release blockers. Follow repository commit and upstream verification rules. Return branch, worktree, commits, remote status, packaged digest, work package and evidence paths, and recommendation for subsequent Forest release qualification. Do not cut the Forest release or alter production.
