"""Exercise the published package from Python, including its PyO3 boundary."""

import json

import pytest

from wepppyo3 import forest_soils


def test_survey_batch_keeps_identity_and_empty_results():
    assert forest_soils.API_VERSION == 1
    layer = {
        "desgnmaster": "A",
        "hzdepb_r": 50,
        "ksat_r": 1,
        "sieveno10_r": 30,
        "wthirdbar_r": 20,
        "wfifteenbar_r": 5,
    }
    jobs = [["b", [[layer]]], ["a", []]]
    first, second = json.loads(forest_soils.derive(json.dumps(jobs)))
    assert first[0] == "b"
    assert first[1]["rows"][0]["smr"] == 70
    assert second == ["a", None]
    with pytest.raises(ValueError):
        forest_soils.derive(json.dumps(jobs + jobs))


def test_base_layers_cross_python_boundary_without_specialization():
    soil = """7778
Any comments:
1 0
'Brown soil' 'L' 2 .2 .75 400000 .001 3
330 1.2 10 1 .3 .1 45 20 2 12 50
900 1.1 20 1 .2 .09 50 15 1 13 55
1 10000 0.1
"""
    jobs = [["profile", {"source": soil, "capacity": 10}]]
    [(key, profile)] = json.loads(forest_soils.inspect(json.dumps(jobs)))
    assert key == "profile"
    ofe = profile["ofes"][0]
    assert "specialization" not in ofe
    assert [row["bottom_mm"] for row in ofe["layers"]] == [330, 900]
