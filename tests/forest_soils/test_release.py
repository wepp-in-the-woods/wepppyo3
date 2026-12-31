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


@pytest.mark.parametrize(
    "bd, ks, fc, wp",
    [
        (None, 12.244374325715883, 0.2557699524001762, 0.1341260396070188),
        (1.45, 14.975089304545318, 0.24865853187087367, 0.12985017473983168),
    ],
)
def test_native_retention_matches_python_reference(bd, ks, fc, wp):
    # Python rosetta 1c22335, H2 and H3, texture percentages 45 / 35 / 20.
    assert forest_soils.ROSETTA_PTF_VERSION == "0.1.0"
    row = dict(desgnmaster="A", hzdepb_r=30, sandtotal_r=45, claytotal_r=20,
               dbthirdbar_r=bd, sieveno10_r=100)
    partial = dict(row, wthirdbar_r=20, ksat_r=0)
    jobs = [["soil", [[row, partial]]]]
    [(key, selected)] = json.loads(forest_soils.derive(json.dumps(jobs)))
    first, second = selected["rows"]
    assert not first["needs_estimate"]
    assert first["ksat_r"] == pytest.approx(ks / 8.64, abs=1e-12)
    assert first["field_cap"] == pytest.approx(fc, abs=1e-12)
    assert first["wilt_pt"] == pytest.approx(wp, abs=1e-12)
    assert second["ksat_r"] == 0 and second["field_cap"] == 0.2
    assert not second["estimated_fc"] and second["estimated_wp"]


def test_bad_density_fails_only_when_needed():
    row = dict(desgnmaster="A", hzdepb_r=30, dbthirdbar_r=99)
    jobs = [["unit", [[row]]]]
    with pytest.raises(ValueError, match="soil unit: Rosetta"):
        forest_soils.derive(json.dumps(jobs))
    row["desgnmaster"] = "O"
    assert json.loads(forest_soils.derive(json.dumps(jobs))) == [["unit", None]]
