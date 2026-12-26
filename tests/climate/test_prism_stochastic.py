"""Regression for MC CALL ID, CLIGEN 5.32300, TOPAZ 143 (WEPP hillslope 25)."""
from pathlib import Path

from wepppyo3.climate import cli_revision


def test_stochastic_prism_repairs_before_rounding(tmp_path, capfd):
    # Six crossed pairs (two hidden by rounding) and an ordered control.
    records = """\
3 12 1 8.1 16.48 0.15 1.01 -1.4 -1.5 127. 2.3 16. -1.6
17 1 7 6.0 7.88 0.02 4.88 1.1 0.9 130. 0.0 0. 0.2
29 4 7 1.5 11.56 0.07 1.01 -3.3 -3.5 444. 5.0 302. -3.6
15 12 8 2.9 7.87 0.05 1.98 1.9 1.9 137. 0.0 0. -7.3
2 4 9 4.0 7.90 0.05 1.01 -4.2 -4.3 402. 4.6 104. -4.4
27 5 9 0.0 0.00 0.00 0.00 -6.9 -7.1 519. 0.0 0. -7.1
28 5 9 0.0 0.00 0.00 0.00 9.3 0.9 549. 3.5 86. 4.6
"""
    source = tmp_path / "id105708.cli"
    output = tmp_path / "_143.cli"
    with Path(__file__).with_name("stochastic.cli").open() as template:
        header = "".join(next(template) for _ in range(15))
    source.write_text(header + records)

    # Hillslope minus watershed normals in Celsius, from the archived rasters.
    high, low = [0.0] * 12, [0.0] * 12
    high[0], low[0] = 0.05057585, 0.25680923
    high[3], low[3] = -0.10583591, 0.12292480
    high[4], low[4] = -0.09743118, 0.16662538
    high[11], low[11] = 0.04354143, 0.23266029
    ppt = [100.0] * 12
    cli_revision(str(source), str(output), ppt, [0.0] * 12, [0.0] * 12, ppt, high, low)

    assert "corrected_days=6 " in capfd.readouterr().out
    revised = [line.split() for line in output.read_text().splitlines()[15:]]
    assert [row[7:9] for row in revised] == [
        ["-1.3", "-1.3"], ["1.2", "1.2"], ["-3.4", "-3.4"], ["2.0", "2.0"],
        ["-4.2", "-4.2"], ["-7.0", "-7.0"], ["9.2", "1.1"],
    ]
    for line, row in zip(records.splitlines(), revised, strict=True):
        original = line.split()
        assert row[:7] + row[9:] == original[:7] + original[9:]
