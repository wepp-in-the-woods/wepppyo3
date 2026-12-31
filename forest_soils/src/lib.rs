//! Value-only V7778 kernels. The caller owns source selection, paths and publication.
// PyO3 0.22 generates a redundant PyErr conversion at each binding.
#![allow(clippy::useless_conversion)]
use pyo3::{exceptions::PyValueError, prelude::*};
use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashSet;
mod geology;
mod profile;
mod survey;
type Result<T> = std::result::Result<T, String>;

fn batch<I: DeserializeOwned, O: Serialize>(
    text: &str,
    run: impl Fn(I) -> Result<O>,
) -> Result<String> {
    let jobs: Vec<(String, I)> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    let mut output = Vec::with_capacity(jobs.len());
    for (key, request) in jobs {
        if key.is_empty()
            || key.contains(['/', '\\', '\0', '\n', '\r'])
            || matches!(key.as_str(), "." | "..")
            || !seen.insert(key.clone())
        {
            return Err("invalid or duplicate soil identity".into());
        }
        let value = run(request).map_err(|e| format!("soil {key}: {e}"))?;
        output.push((key, value));
    }
    serde_json::to_string(&output).map_err(|e| e.to_string())
}

#[pyfunction]
fn derive(py: Python<'_>, requests: &str) -> PyResult<String> {
    py.allow_threads(|| batch(requests, survey::derive))
        .map_err(PyValueError::new_err)
}
#[pyfunction]
fn inspect(py: Python<'_>, requests: &str) -> PyResult<String> {
    py.allow_threads(|| batch(requests, profile::inspect))
        .map_err(PyValueError::new_err)
}
#[pymodule]
fn forest_soils(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("API_VERSION", 1)?;
    m.add("SURVEY_API_VERSION", 2)?;
    m.add_class::<geology::SurveyCatalog>()?;
    m.add("ROSETTA_PTF_VERSION", "0.1.0")?;
    m.add_function(wrap_pyfunction!(derive, m)?)?;
    m.add_function(wrap_pyfunction!(inspect, m)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const SOIL: &str = "7778\n# generated\nAny comments:\n1 0\n'Brown soil' 'L' 2 .2 .75 400000 .001 3\n330 1.2 10 1 .3 .1 45 20 2 12 50\n900 1.1 20 1 .2 .09 50 15 1 13 55\n1 10000 0.1\n";
    fn inspect_value(s: &str) -> Result<Value> {
        let input = json!([["21",{"source":s,"capacity":10}]]);
        let rows = batch(&input.to_string(), profile::inspect)?;
        Ok(serde_json::from_str::<Value>(&rows).unwrap()[0][1].take())
    }

    #[test]
    fn masked_component_restriction_and_capped_mass() {
        let layer = json!({"desgnmaster":"A","hzdepb_r":50,"ksat_r":1,"sieveno10_r":30,
            "wthirdbar_r":20,"wfifteenbar_r":5});
        let input = json!([["1",[[{"desgnmaster":"O"}],[layer,layer]]],["2",[]]]);
        let output: Value =
            serde_json::from_str(&batch(&input.to_string(), survey::derive).unwrap()).unwrap();
        let selection = &output[0][1];
        assert_eq!(selection["index"], 1);
        assert_eq!(selection["count"], 1);
        assert_eq!(selection["restriction"], 1);
        let row = &selection["rows"][0];
        assert_eq!(row["anisotropy"], 10.);
        assert_eq!(row["smr"], 70.);
        assert_eq!(row["field_cap"], 0.4);
        assert_eq!(row["wilt_pt"], 0.1);
        assert_eq!(row["needs_estimate"], false);
        assert!(output[1][1].is_null());
    }

    #[test]
    fn estimate_only_missing_properties() {
        let input = json!([["1",[[{"desgnmaster":"A","hzdepb_r":55,"sieveno10_r":100,
            "wthirdbar_r":20,"estimate":{"ks":8.64,"fc":0.3,"wp":0.1}}]]]]);
        let output: Value =
            serde_json::from_str(&batch(&input.to_string(), survey::derive).unwrap()).unwrap();
        let row = &output[0][1]["rows"][0];
        assert_eq!(row["anisotropy"], 1.);
        assert_eq!(row["ksat_r"], 1.);
        assert_eq!(row["field_cap"], 0.2);
        assert_eq!(row["wilt_pt"], 0.1);
    }

    #[test]
    fn derived_conductivity_controls_restriction_in_one_call() {
        let input = json!([["1",[[{"desgnmaster":"A","hzdepb_r":30,"ksat_r":9,
            "wthirdbar_r":20,"wfifteenbar_r":5,"dbthirdbar_r":99},
            {"desgnmaster":"B","hzdepb_r":60,"sandtotal_r":45,"claytotal_r":20,
             "sieveno10_r":100,"wthirdbar_r":10,"wfifteenbar_r":20}]]]]);
        let output: Value =
            serde_json::from_str(&batch(&input.to_string(), survey::derive).unwrap()).unwrap();
        let selection = &output[0][1];
        assert_eq!(selection["restriction"], 1);
        assert_eq!(selection["count"], 1);
        let row = &selection["rows"][1];
        assert_eq!(selection["bed_ksat"], row["ksat_r"]);
        assert_eq!(row["estimated_fc"], true);
        assert_eq!(row["estimated_wp"], true);
        assert_eq!(row["needs_estimate"], false);
        assert!(row["field_cap"].as_f64().unwrap() > row["wilt_pt"].as_f64().unwrap());
    }

    #[test]
    fn preserves_base_before_specialization() {
        let profile = inspect_value(SOIL).unwrap();
        assert_eq!(profile["schema"], "wepp-forest-soil-v1");
        assert_eq!(profile["frost_and_conductivity_adjustment"], false);
        let o = &profile["ofes"][0];
        assert_eq!(o["name"], "Brown soil");
        assert_eq!(o["layers"][0]["bottom_mm"], 330.);
        assert_eq!(o["layers"][0]["vertical_ksat_mm_h"], 10.);
        assert!(o.get("specialization").is_none());
    }
    #[test]
    fn identity_shape_and_policy_rejection() {
        for jobs in [r#"[["1",[]],["1",[]]]"#, r#"[["../bad",[]]]"#] {
            assert!(batch(jobs, survey::derive).is_err());
        }
        for invalid in [
            SOIL.replace("7778", "9002"),
            SOIL.replace("900", "100"),
            SOIL.replace(".3 .1", "NaN .1"),
            SOIL.replace("generated", "WEPPPY_RETENTION_POLICY=x"),
        ] {
            assert!(inspect_value(&invalid).is_err());
        }
    }
}
