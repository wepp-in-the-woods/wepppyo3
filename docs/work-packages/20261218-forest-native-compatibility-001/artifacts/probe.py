"""Run once per release root, with the pinned plan and the fresh connected case."""
import hashlib
import importlib.metadata
import os
from pathlib import Path
import sys
import sysconfig
import tempfile

import wepppyo3
import wepppyo3.wepp_interchange as w
from wepppy.query_engine import activate

root = Path(os.environ["WEPPPYO3_INTERCHANGE_RELEASE_ROOT"]).resolve()
print(sys.executable, sys.version, sysconfig.get_config_var("SOABI"))
for mod in (wepppyo3, w, w.wepp_interchange_rust):
    path = Path(mod.__file__).resolve()
    assert path.is_relative_to(root)
    print(path, hashlib.sha256(path.read_bytes()).hexdigest())
print("activate", activate.__file__)
for name in ("pyarrow", "duckdb", "numpy", "pandas", "pytest"):
    print(name, importlib.metadata.version(name))
print("API", sorted(k for k in dir(w) if not k.startswith("_") and callable(getattr(w, k))))

out = Path(sys.argv[1]).resolve() / "output"
shard = str(out / "H1.hbp")
folder = out / "interchange"
wat = str(folder / "H.wat.parquet")
entry = next(e for e in w.catalog_scan(str(folder)) if e["path"] == "H.wat.parquet")
print("WAT fields", len(entry.get("schema", {}).get("fields", [])))
with tempfile.TemporaryDirectory() as d:
    def dest(name):
        return str(Path(d) / name)

    for name, operation in [
        ("columns", lambda: len(w.hillslope_pass_to_columns(shard, 1, 2, pass_family="hbp")["year"])),
        ("writer", lambda: w.hillslope_pass_files_to_parquet([shard], dest("pass.parquet"), 1, 2)["rows_written"]),
        ("header", lambda: w.ag_fields_hbp_header(shard)),
        ("weighted", lambda: w.combine_weighted_hillslope_pass_files(
            [("hill", shard, 1.)], dest("H2.hbp"), 1., "p2.cli")),
        ("IDs", lambda: w.hillslope_watbal_wepp_ids(wat)),
        ("annual", lambda: w.hillslope_watbal_to_parquet(wat, dest("water.parquet"), {1: 11})),
        ("total", lambda: w.totalwatsed3_to_parquet(
            str(folder / "H.pass.parquet"), wat, dest("total.parquet"), 0., 0., 0., 1, 2,
            str(folder / "H.soil.parquet"), str(folder / "H.element.parquet"))["rows_written"]),
    ]:
        try:
            print(name, operation())
        except (RuntimeError, ValueError, OSError) as exc:
            print(name, type(exc).__name__, exc)
    assert not Path(dest("H2.hbp")).exists()
