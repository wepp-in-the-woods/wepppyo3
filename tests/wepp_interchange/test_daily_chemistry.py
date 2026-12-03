"""Exercise the native structure independently of Forest's common-layer limit."""
from datetime import date, timedelta
from pathlib import Path

import pyarrow.parquet as pq
import pytest
from wepppyo3.wepp_interchange import hillslope_chemistry_to_parquet

FIXTURE = Path(__file__).resolve().parents[2] / "wepp_interchange/tests/fixtures/daily_chemistry.txt"


def write_source(path, layers, slots):
    names, units, surface, deep = FIXTURE.read_text().splitlines()
    with path.open("w") as stream:
        for header in (names, units):
            print(header[:877] + header[877:] * slots, file=stream)
        for offset in range(366):
            d = date(2008, 1, 1) + timedelta(days=offset)
            for ofe, count in enumerate(layers, 1):
                for layer in range(1, count + 1):
                    row = surface if layer == 1 else deep
                    keys = f"{d.year:4}{d.month:8}{d.day:6}{ofe:6}{layer:13}"
                    block = row[877:].ljust(90)
                    print(keys + row[37:877] + block * slots, file=stream)


def test_layouts_and_missing_slots(tmp_path):
    sources = []
    for hill, layers, slots in [(2, [2, 1], 2), (4, [1], 1)]:
        path = tmp_path / f"p{hill}.txt"
        write_source(path, layers, slots)
        sources.append((hill, str(path), 2008, 1, layers))
    out = tmp_path / "daily.parquet"
    hillslope_chemistry_to_parquet(sources, str(out))
    table = pq.read_table(out)
    assert table.schema.metadata[b"dataset_version"] == b"1.2"
    assert table.num_rows == 366 * 4
    assert table["ofe_id"][:3].to_pylist() == [1, 1, 2]
    assert table["date"][59 * 3].as_py() == date(2008, 2, 29)
    assert table["nitrate_n"][:2].to_pylist() == [6.171, 6.127]
    assert table["runoff_p"][:2].to_pylist() == [0, None]
    assert table["lateral_pest_2"][:2].to_pylist() == [0, 0]
    assert table["runoff_pest_2"][:2].to_pylist() == [0, None]
    assert table["soc_pest_2"][-1].as_py() is None
    assert table.schema.field("sediment_yield").metadata[b"units"] == b"kg"


@pytest.mark.parametrize("change,record", [
    (lambda lines: lines[:3], 4),
    (lambda lines: [*lines[:2], lines[2].replace("6.171", "*****")], 3),
    (lambda lines: [*lines[:3], lines[2]], 4),
    (lambda lines: [lines[0], lines[1].replace("(mm)", "(cm)")], 2),
    (lambda lines: [lines[0].replace("NITRATE-N", "NITRATE-P")], 1),
    (lambda lines: [*lines[:2], lines[2].replace("6.171", "  NaN")], 3),
])
def test_corruption(tmp_path, change, record):
    path = tmp_path / "p8.txt"
    path.write_text("\n".join(change(FIXTURE.read_text().splitlines())) + "\n")
    with pytest.raises(ValueError, match=rf"hillslope 8 .*p8.txt record {record}"):
        hillslope_chemistry_to_parquet([(8, str(path), 2008, 1, [2])], str(tmp_path / "stage"))
