use super::*;

fn run(v: Value) -> Value {
    let mut c = SurveyCatalog::continental();
    let mut donor = super::tests::reference();
    donor["component"][0]["cokey"] = json!("99");
    for h in donor["chorizon"].as_array_mut().unwrap() {
        h["cokey"] = json!("99");
    }
    let mut p = parts(donor).2.pop().unwrap();
    p.c.cokey = "29012380".into();
    p.c.mukey = "349503".into();
    c.pool.by_name.insert("rothican".into(), vec![p]);
    let (m, area, items) = parts(v);
    c.complete(m, area, items).unwrap()
}
fn parts(v: Value) -> (Map, String, Vec<Part>) {
    serde_json::from_value::<Evidence>(v)
        .unwrap()
        .parts(true)
        .unwrap()
        .pop()
        .unwrap()
}
fn contact(depth: i32) -> Value {
    json!({"corestrictkey":"9","cokey":"3","reskind":"Lithic bedrock","resdept_r":depth})
}

#[test]
fn independent_surface_signals_win_over_soil_defaults() {
    for (path, value) in [
        ("/component/0/compname", "Rock outcrop"),
        ("/component/0/compkind", "Rock outcrop"),
        ("/chorizon/0/hzname", "2R"),
        ("/chorizon/0/hzname", "Cr"),
        ("/chorizon/0/desgnmaster", "R"),
        ("/chtexturegrp/0/texture", "uwb"),
        ("/chtexturegrp/0/texture", "WB"),
    ] {
        let mut v = super::tests::reference();
        *v.pointer_mut(path).unwrap() = json!(value);
        let r = run(v);
        assert_eq!(r["bedrock_pct"], 100., "{path}");
        assert!(r["mineral"].is_null());
    }
    let mut v = super::tests::reference();
    v["component"][0]["compname"] = json!("Rubble land");
    assert_eq!(run(v.clone())["rock_pct"], 50.);
    v["corestrictions"] = json!([contact(0)]);
    let r = run(v);
    assert_eq!(r["rock_pct"], 100.);
    assert_eq!(r["rubble_pct"], 0.);
    assert!(r["reasons"]
        .as_array()
        .unwrap()
        .contains(&json!("surface_conflict")));
}

#[test]
fn soil_above_contact_and_zero_boundary_are_retained() {
    let mut v = super::tests::reference();
    v["chtexturegrp"][0]["texture"] = json!("STX-L");
    v["chorizon"][1]["hzname"] = json!("Cr");
    v["chorizon"][1]["ksat_r"] = json!(0.);
    v["corestrictions"] = json!([contact(30), contact(15)]);
    let r = run(v.clone());
    assert_eq!(r["rock_pct"], 0.);
    assert_eq!(r["mineral"]["layers"][0]["bottom_mm"], 150);
    assert_eq!(r["mineral"]["bottom_boundary"]["conductivity_mm_h"], 0.);
    v["chorizon"][1]["ksat_r"] = Value::Null;
    v["corestrictions"][1]["resdept_r"] = json!(3);
    let r = run(v.clone());
    assert_eq!(r["mineral"]["layers"][0]["bottom_mm"], 30);
    assert_eq!(r["mineral"]["bottom_boundary"]["conductivity_mm_h"], 0.10);
    v["chorizon"] = json!([]);
    v["chtexturegrp"] = json!([]);
    let r = run(v);
    assert_eq!(r["substitute"]["scope"], "national_center");
    assert_eq!(r["mineral"]["layers"][0]["bottom_mm"], 30);
}

#[test]
fn distinguish_missing_and_zero_shares() {
    let mut v = super::tests::reference();
    v["component"]
        .as_array_mut()
        .unwrap()
        .push(json!({"mukey":"1","cokey":"55","compname":"Talus"}));
    let r = run(v.clone());
    assert!(r["rock_pct"].as_f64().unwrap() > 0.);
    v["component"][0]["comppct_r"] = json!(70);
    let r = run(v.clone());
    assert_eq!(r["rubble_pct"], 30.);
    assert_eq!(r["rock_pct"], 15.);
    v["component"][1]["comppct_r"] = json!(0);
    let r = run(v);
    assert_eq!(r["rubble_pct"], 0.);
    assert_eq!(r["unidentified_pct"], 30.);
}
