"""Run write once per build, then read the common directory with each build."""
from hashlib import sha256
import os
from pathlib import Path
from statistics import median
import sys
from time import perf_counter

import pyarrow.parquet as pq
import wepppyo3.wepp_interchange as w

root, label = Path(sys.argv[1]), sys.argv[2]
extension = Path(w.wepp_interchange_rust.__file__).resolve()
assert extension.is_relative_to(Path(os.environ["WEPPPYO3_INTERCHANGE_RELEASE_ROOT"]).resolve())
print(label, extension, sha256(extension.read_bytes()).hexdigest())
if len(sys.argv) == 4:
    for profile in ("hourly", "sources"):
        hbp = Path(sys.argv[3]) / profile / "H1.hbp"
        path = root / f"{profile}-{label}.parquet"
        w.hillslope_pass_files_to_parquet([str(hbp)], str(path), 1, 2)
        assert pq.read_table(path).to_pydict() == w.hillslope_pass_to_columns(str(hbp), 1, 2)
else:
    for profile in ("hourly", "sources"):
        tables = [pq.read_table(path) for path in sorted(root.glob(f"{profile}-*.parquet"))]
        assert len(tables) == 3 and len(tables[0]) == 1095
        assert all(t.equals(tables[0], check_metadata=True) for t in tables)
    entries = w.catalog_scan(str(root))
    assert len(entries) == 6
    for e in entries:
        path = root / e["path"]
        assert len(e["schema"]["fields"]) == 32
        assert w.hillslope_watbal_wepp_ids(str(path)) == [1]
    samples = []
    for _ in range(31):
        start = perf_counter()
        assert w.catalog_scan(str(root)) == entries
        samples.append(perf_counter() - start)
    print("six legacy files, median warm scan ms", round(1000*median(samples), 3))
