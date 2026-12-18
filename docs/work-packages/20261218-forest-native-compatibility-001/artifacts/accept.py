"""Original-byte acceptance. Run with the four retained roots and fresh Grand Lake."""
from hashlib import sha256
import math
import os
from pathlib import Path
import shutil
import sys
import tempfile
from types import SimpleNamespace

import duckdb
import numpy as np
import pyarrow.parquet as pq
from wepppy.wepp.interchange.totalwatsed3 import run_totalwatsed3
import wepppyo3.wepp_interchange as w

extension = Path(w.wepp_interchange_rust.__file__).resolve()
assert extension.is_relative_to(Path(os.environ["WEPPPYO3_INTERCHANGE_RELEASE_ROOT"]).resolve())
print(extension, sha256(extension.read_bytes()).hexdigest())
db = duckdb.connect(config={"threads": 1})
eps = sys.float_info.epsilon


def catalog(base, count):
    entries = {e["path"]: e for e in w.catalog_scan(str(base)) if e["extension"] == ".parquet"}
    files = sorted(base.rglob("*.parquet"))
    assert len(files) == len(entries) == count
    fields = rows = 0
    for path in files:
        schema = pq.read_schema(path)
        expected = [
            dict(name=f.name, type=str(f.type), **{k.decode(): v.decode() for k, v in f.metadata.items()})
            for f in schema
        ]
        entry = entries[path.relative_to(base).as_posix()]
        assert entry["schema"]["fields"] == expected, entry
        assert "schema_error" not in entry
        if path.name == "H.wat.parquet":
            assert len(expected) == 32
        if path.name == "H.wq.daily.parquet":
            assert schema.metadata[b"schema_version"] == b"2"
            assert expected[1]["type"] == "date32[day]" and "mobile_p" in schema.names
        # Fetch values from every column, including nulls. Keep physical order.
        data = pq.read_table(path)
        result = db.execute("select * from read_parquet(?)", [str(path)]).fetchall()
        assert len(result) == len(data)
        for a, b in zip(data.to_pylist(), result, strict=True):
            for x, y in zip(a.values(), b, strict=True):
                assert x == y or (isinstance(x, float) and math.isnan(x) and math.isnan(y)), (path, x, y)
        fields += len(expected)
        rows += len(data)
    print(base, "catalog", count, "fields", fields, "queried rows", rows)


def annual(folder, dest, ids, days):
    wat = str(folder / "H.wat.parquet")
    assert w.hillslope_watbal_wepp_ids(wat) == ids
    mapping = {i: 10 + i for i in ids}
    info = w.hillslope_watbal_to_parquet(wat, str(dest), mapping)
    assert info["input_rows"] == days * info["ofe_keys"]
    cache = pq.read_table(dest)
    assert cache.schema.metadata[b"hillslope_watbal_aggregation"] == b"mofe-water-v2"
    source = pq.read_table(folder / "H.wat.annual.parquet")
    assert len(cache) == len(source) == info["rows_written"]
    # Forest audit.py independently reduces daily OFE rows into these eight fields.
    expected = sorted((mapping[r["wepp_id"]], *list(r.values())[1:]) for r in source.to_pylist())
    actual = sorted(tuple(r.values()) for r in cache.to_pylist())
    worst = (0.,)
    for a, b in zip(actual, expected, strict=True):
        assert a[:2] == b[:2]
        for name, x, y in zip(source.column_names[2:], a[2:], b[2:], strict=True):
            assert math.isclose(x, y, rel_tol=(366 + 2 * info["ofe_keys"] + 8) * eps), (a, b)
            worst = max(worst, (abs(x-y), a[:2], name, x, y))
    print("annual", info, "worst", worst)
    if days == 365:
        assert len(actual) == 2
        print("Grand Lake", actual)
    return info["ofe_keys"]


def total(folder, dest, days, planes, gw):
    for key in ("pass", "wat", "element", "soil"):
        src = folder / f"H.{key}.parquet"
        assert shutil.copyfile(src, dest / src.name).read_bytes() == src.read_bytes()
    initial, bf, ds = gw or (0., 0., 0.)
    opts = SimpleNamespace(gwstorage=initial, bfcoeff=bf, dscoeff=ds)
    result = pq.read_table(run_totalwatsed3(dest, opts))
    native = pq.read_table(folder / "totalwatsed3.parquet")
    assert len(result) == len(native) == days and result.schema.equals(native.schema)
    worst = (0.,)
    for key in native.column_names:
        assert result[key].is_null().equals(native[key].is_null())
        a, b = result[key].to_numpy(), native[key].to_numpy()
        if key == "Reservoir Volume" and not gw:
            assert not b.any()
            # Legacy numeric zeros retain recharge after the initial day.
            np.testing.assert_allclose(a, np.cumsum([0., *native["Percolation"].to_pylist()[1:]]),
                                       rtol=(2*planes + 8*days)*eps, atol=0)
            print("disabled reservoir mm", float(max(a)), float(max(b)))
        else:
            np.testing.assert_allclose(a, b, rtol=(2*planes + 8*days)*eps, atol=0, equal_nan=True)
            if not result[key].equals(native[key]):
                i = int(np.nanargmax(abs(a-b)))
                worst = max(worst, (float(abs(a[i]-b[i])), key, native["year"][i].as_py(),
                                    native["julian"][i].as_py(), float(a[i]), float(b[i]),
                                    float(np.nansum(a)), float(np.nansum(b))))
    print("daily", days, "fields", len(native.schema), "worst", worst)


def passes(out, dest, days):
    for path in sorted(out.glob("H*.hbp")):
        cols = w.hillslope_pass_to_columns(str(path), 1, 2, pass_family="hbp")
        stored = dest / "daily.parquet"
        w.hillslope_pass_files_to_parquet([str(path)], str(stored), 1, 2)
        assert len(cols["year"]) == days and cols == pq.read_table(stored).to_pydict()
        if days == 366:
            assert (cols["month"][59], cols["day_of_month"][59]) == (2, 29)
        if path.read_bytes()[10:12] == b"\x02\x00":
            target = dest / "H9.hbp"
            for operation in (
                lambda: w.ag_fields_hbp_header(str(path)),
                lambda: w.combine_weighted_hillslope_pass_files(
                    [("hill", str(path), 1.)], str(target), 1., "p9.cli"),
            ):
                try:
                    operation()
                except ValueError as exc:
                    assert "requires daily or source-component HBP inputs" in str(exc)
                else:
                    raise AssertionError("accepted interval routing")
            assert not target.exists()
        else:
            climate, area = w.ag_fields_hbp_header(str(path))
            assert climate and area > 0
        print(path.name, days, "events", cols["event"].count("EVENT"))


for arg, count, days in zip(sys.argv[1:], [23, 16, 10, 9, 22], [365, 366, 366, 1095, 365], strict=True):
    base = Path(arg).resolve()
    catalog(base, count)
    folder = base / "output/interchange"
    gw = (200., .04, .01) if days == 366 else None
    with tempfile.TemporaryDirectory() as tmp:
        dest = Path(tmp)
        planes = annual(folder, dest / "annual.parquet", [1, 2, 3, 4] if gw else [1], days)
        total(folder, dest, days, planes, gw)
        passes(folder.parent, dest, days)
