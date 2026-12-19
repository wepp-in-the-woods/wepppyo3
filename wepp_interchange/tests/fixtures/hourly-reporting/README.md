# Daily HBP reporting controls

## Forest 2.1 profiles

Forest 8f99e3563 generated these two H1.hbp files with the optional WQ
hillslope executable and the mixed runoff inputs staged by
tests/test_hbp_return_components.py. The default profile produced hourly.hbp.
WEPP_HBP_PROFILE=sources produced sources.hbp. Both cover the same 1,095
physical days. Compare daily runoff, groundwater and sediment across the
two layouts. Only the source profile supplies SRC3 routing operands.

## Rust 2.2 interval profile

`interval.hbp` is the synthetic groundwater control from
[prepare.sh](https://github.com/wepp-in-the-woods/wepp-forest-rs/blob/e8d59ca6e855082a7eea9e98eb5ebba8a0a2c6c6/docs/work-packages/20261216_wepppyo3_hbp22/prepare.sh).
Copy `groundwater/H1.hbp` from that run to reproduce it. SHA-256 is
`e7d05ffa81a1f533331b18e422c7a86a087e9aa77677e0f53cc59df7a9730d6e`.

`confirmed` - Grand Lake day 59 ends with a late pulse. The first hour
of day 60 receives more water and sediment. Day 59 has 364.82244873 m^3
of surface runoff, 20.772708893 m^3 of baseflow and 10.386354446 m^3 of
deep seepage. The last two fields follow the 864 interval values.
There are 365 report dates and one common-year padding slot.

From the repository root with CPython 3.12, PyArrow and pytest, run
the reader checks against a scratch build. The extension at `fd01cc0`
predates this input layout.

```bash
set -eu
export PYO3_PYTHON=$(command -v python3.12)
cargo test -p wepp_interchange_rust
cargo build --release -p wepp_interchange_rust
stage=$(mktemp -d)
base=release/linux/py312/wepppyo3
dest="$stage/wepppyo3/wepp_interchange"
mkdir -p "$dest"
cp "$base/__init__.py" "$stage/wepppyo3/"
cp "$base/wepp_interchange/__init__.py" "$dest/"
cp target/release/libwepp_interchange_rust.so "$dest/wepp_interchange_rust.so"
PYTHONPATH="$stage" "$PYO3_PYTHON" -B -m pytest -q tests/wepp_interchange/test_native_parquet_writers.py
```

## Interval panels

`confirmed` — The HBP 2.3 controls come from the
[Forest fixture generator](https://github.com/wepp-in-the-woods/wepp-forest-rs/blob/3b208ff/docs/work-packages/20261219_hbp23/fixtures.py).
It copies the compressed blocks unchanged and adds the two example
constituents once per hillslope. The producer is
`wepp-forest-rs/interval-pollutants-v1`. Every day uses payload minor 2.
Copy a fixture to `H1.hbp` before reading it.

| File | History | SHA-256 |
| --- | --- | --- |
| `panel.hbp` | Same as `interval.hbp`, including the midnight storm and groundwater | `2baa43917b3f36e8d1e5b9d4a80fd1210c54b5b926af938e23d1719bc1617bef` |
| `panel-dry.hbp` | Grand Lake with precipitation removed, no surface EVENT | `d8dc0efee8421502e888fd93d5a98c1e3d1544862de1b877a6b7990450f893fd` |

Run the staged test command above on all of `tests/wepp_interchange`.
The source tests exercise corrupt metadata and payloads with corrected
checksums. The daily tables keep the existing fields and units. Neither
AgFields entry point can preserve the panel or the 600 s arrivals.
