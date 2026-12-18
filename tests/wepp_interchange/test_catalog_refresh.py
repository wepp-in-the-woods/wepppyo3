"""Catalog metadata parity, maintenance exclusion, and serving heartbeat regression."""
import threading
import time

import pyarrow as pa
import pyarrow.parquet as pq

from wepppyo3.wepp_interchange import catalog_scan


def test_catalog_parity_and_refresh_exclusion(tmp_path):
    source = tmp_path / "soils.parquet"
    pq.write_table(pa.table({"topaz_id": [11, 12], "mukey": ["a", "b"]}), source)
    refresh = tmp_path / "_query_engine" / "refresh"
    refresh.mkdir(parents=True)
    (refresh / "status.json").write_text('{}')
    (tmp_path / "status-alias.json").symlink_to(refresh / "status.json")
    entries = catalog_scan(str(tmp_path))
    assert [entry["path"] for entry in entries] == ["soils.parquet"]
    assert entries[0]["size_bytes"] == source.stat().st_size
    assert entries[0]["schema"]["fields"] == [
        {"name": "topaz_id", "type": "int64"},
        {"name": "mukey", "type": "string"},
    ]
    assert (refresh / "status.json").read_text() == '{}'


def test_catalog_scan_allows_python_heartbeat(tmp_path):
    # A real directory traversal, not a mocked native call. Enough entries to
    # observe a heartbeat strictly inside the call, excluding boundary races.
    for index in range(12000):
        (tmp_path / f"asset-{index}.json").write_text('{}')
    beats = []
    stop = threading.Event()

    def heartbeat():
        while not stop.wait(0.001):
            beats.append(time.monotonic())

    thread = threading.Thread(target=heartbeat)
    thread.start()
    try:
        started = time.monotonic()
        entries = catalog_scan(str(tmp_path))
        ended = time.monotonic()
    finally:
        stop.set()
        thread.join()
    assert len(entries) == 12000
    assert any(started + 0.005 < beat < ended - 0.005 for beat in beats), (
        f"Python heartbeat did not run inside catalog scan ({ended - started:.3f}s)"
    )


def test_mixed_column_orders_and_legacy_empty_schema(tmp_path):
    from pathlib import Path
    from shutil import copyfile

    fixtures = Path(__file__).parents[2] / "wepp_interchange/tests/fixtures/column-orders"
    mixed = tmp_path / "mixed.parquet"
    copyfile(fixtures / mixed.name, mixed)
    legacy = tmp_path / "legacy.parquet"
    schema = pa.schema([
        pa.field("id", pa.int32(), metadata={"description": "Identifier"}),
        pa.field("depth", pa.float64(), metadata={"units": "mm", "description": "Depth"}),
    ])
    pq.write_table(schema.empty_table(), legacy)
    entries = catalog_scan(str(tmp_path))
    assert [e["path"] for e in entries] == [legacy.name, mixed.name]
    assert entries[0]["schema"]["fields"] == [
        {"name": "id", "type": "int32", "description": "Identifier"},
        {"name": "depth", "type": "double", "units": "mm", "description": "Depth"},
    ]
    assert entries[1]["schema"]["fields"] == [
        {"name": field.name, "type": str(field.type)} for field in pq.read_schema(mixed)
    ]


def test_failed_schema_keeps_other_entries_and_reports_cause(tmp_path):
    import pytest
    from wepppyo3.wepp_interchange import hillslope_watbal_wepp_ids

    base = tmp_path / "run"
    base.mkdir()
    good = base / "valid.parquet"
    pq.write_table(pa.table({"wepp_id": [1]}), good)
    (base / "bad.parquet").write_bytes(b"not parquet")
    (base / "short.parquet").write_bytes(good.read_bytes()[:-5])
    (base / "external.parquet").symlink_to(tmp_path / "outside.parquet")
    (tmp_path / "outside.parquet").write_bytes(b"not allowed")
    entries = catalog_scan(str(base))
    assert [e["path"] for e in entries] == ["bad.parquet", "short.parquet", good.name]
    assert entries[-1]["schema"]["fields"] == [{"name": "wepp_id", "type": "int64"}]
    for entry in entries[:-1]:
        assert "schema" not in entry
        assert entry["path"] in entry["schema_error"]
        assert "footer" in entry["schema_error"].lower()
        with pytest.raises(ValueError, match=entry["path"]):
            hillslope_watbal_wepp_ids(str(base / entry["path"]))
    good.unlink()
    with pytest.raises(OSError, match="valid.parquet"):
        hillslope_watbal_wepp_ids(str(good))
