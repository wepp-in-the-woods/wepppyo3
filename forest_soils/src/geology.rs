//! Forest survey v1. Resolve geology before the API 1 mineral equations.
//! The Python adapter validates release, complete source rows and relationships.
use super::survey;
use pyo3::{exceptions::PyValueError, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
mod catalog;
mod coverage;
mod mineral;
use catalog::Pool;
use mineral::Profile;

#[derive(Deserialize)]
struct Evidence {
    mapunit: Vec<Map>,
    legend: Vec<Legend>,
    component: Vec<Component>,
    corestrictions: Vec<Contact>,
    chorizon: Vec<Layer>,
    chtexturegrp: Vec<Texture>,
    chfrags: Vec<Fragment>,
}
#[derive(Deserialize)]
struct Map {
    mukey: String,
    muname: String,
    lkey: String,
}
#[derive(Deserialize)]
struct Legend {
    lkey: String,
    areasymbol: String,
}
#[derive(Deserialize)]
struct Component {
    mukey: String,
    cokey: String,
    compname: Option<String>,
    compkind: Option<String>,
    localphase: Option<String>,
    otherph: Option<String>,
    comppct_r: Option<i32>,
    taxorder: Option<String>,
    albedodry_r: Option<f64>,
}
#[derive(Deserialize, Serialize)]
struct Contact {
    cokey: String,
    corestrictkey: String,
    reskind: Option<String>,
    resdept_r: Option<i32>,
}
#[derive(Deserialize)]
struct Texture {
    chkey: String,
    texture: Option<String>,
    rvindicator: Option<String>,
    texdesc: Option<String>,
}
#[derive(Deserialize)]
struct Fragment {
    chkey: String,
    fragvol_r: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Layer {
    cokey: String,
    chkey: String,
    hzname: Option<String>,
    desgnmaster: Option<String>,
    hzdept_r: Option<i32>,
    hzdepb_r: Option<i32>,
    sandtotal_r: Option<f64>,
    silttotal_r: Option<f64>,
    claytotal_r: Option<f64>,
    sandvf_r: Option<f64>,
    dbthirdbar_r: Option<f64>,
    om_r: Option<f64>,
    cec7_r: Option<f64>,
    ksat_r: Option<f64>,
    wthirdbar_r: Option<f64>,
    wfifteenbar_r: Option<f64>,
    sieveno10_r: Option<f64>,
    fraggt10_r: Option<f64>,
    frag3to10_r: Option<f64>,
    kffact: Option<String>,
    #[serde(skip)]
    texture: Option<String>,
    #[serde(skip)]
    volume: Option<f64>,
}
type Reasons = BTreeSet<&'static str>;
struct Part {
    c: Component,
    area: String,
    name: String,
    material: &'static str,
    contact: Option<i32>,
    boundary: Option<f64>,
    restrictions: Vec<Contact>,
    layers: Vec<Layer>,
    issues: Reasons,
    signals: Reasons,
}
impl Part {
    fn classify(&mut self) -> &'static str {
        let n = self.name.as_str();
        let top_r = self
            .layers
            .iter()
            .filter(|l| l.desgnmaster.as_deref() == Some("R"))
            .filter_map(|l| l.hzdept_r)
            .min();
        let lithic = self
            .restrictions
            .iter()
            .filter(|r| r.reskind.as_deref() == Some("Lithic bedrock"))
            .filter_map(|r| r.resdept_r)
            .min();
        let mut contact = top_r.into_iter().chain(lithic).chain(self.contact).min();
        for r in &self.restrictions {
            match r.reskind.as_deref() {
                Some("Lithic bedrock") if r.resdept_r == lithic && lithic.is_some() => (),
                Some("Paralithic bedrock" | "Densic bedrock") => {
                    contact = contact.into_iter().chain(r.resdept_r).min();
                    self.issues.insert("weathered_contact");
                }
                _ => {
                    self.issues.insert("restriction_review");
                }
            }
        }
        if lithic != top_r {
            self.issues.insert("contact_disagreement");
        }
        self.contact = contact;
        if let Some(depth) = contact {
            self.boundary = self
                .layers
                .iter()
                .find(|l| l.hzdept_r == Some(depth))
                .and_then(|l| l.ksat_r);
        }
        if n.contains("rubble") || n.contains("talus") {
            return "rubble";
        }
        if n == "rock outcrop" && top_r == Some(0) && lithic == Some(0) {
            return "outcrop";
        }
        if contact == Some(0) || n.contains("outcrop") {
            return "uncertain_rock";
        }
        if n == "water" {
            return "water";
        }
        if n.starts_with("urban land") {
            return "urban";
        }
        if self.c.compkind.as_deref() == Some("Miscellaneous area") {
            return "miscellaneous";
        }
        if self.c.compkind.is_none() || n.is_empty() || n.starts_with("unnamed") {
            return "unknown";
        }
        if self.c.taxorder.as_deref() == Some("Histosols") {
            return "organic";
        }
        if self.layers.is_empty() {
            return "no_horizons";
        }
        let mut previous = 0;
        let mut mineral = false;
        for l in &self.layers {
            let (Some(top), Some(base)) = (l.hzdept_r, l.hzdepb_r) else {
                return "interval_review";
            };
            if top != previous || base <= top {
                return "interval_review";
            }
            previous = base;
            if contact.is_some_and(|d| top >= d) {
                break;
            }
            let master = l.desgnmaster.as_deref().unwrap_or("");
            let label = l
                .hzname
                .as_deref()
                .unwrap_or("")
                .trim_start_matches(|c: char| c.is_ascii_digit());
            if label.starts_with('R')
                || label.starts_with("Cr")
                || matches!(master, "" | "R" | "W" | "M")
            {
                return "material_review";
            }
            if master.starts_with('O') {
                if mineral {
                    return "interval_review";
                }
            } else {
                mineral = true;
            }
        }
        if !mineral {
            return "organic";
        }
        if contact.is_some_and(|d| previous < d) {
            return "interval_review";
        }
        self.layers.retain(|l| {
            !l.desgnmaster.as_deref().unwrap_or("").starts_with('O')
                && contact.is_none_or(|d| l.hzdept_r.unwrap() < d)
        });
        if let Some(depth) = contact {
            if let Some(last) = self.layers.last_mut() {
                last.hzdepb_r = last.hzdepb_r.map(|x| x.min(depth));
            }
        }
        "mineral"
    }
}
fn group<T>(items: Vec<T>, key: impl Fn(&T) -> &str) -> HashMap<String, Vec<T>> {
    let mut result = HashMap::<String, Vec<T>>::new();
    for item in items {
        result.entry(key(&item).to_owned()).or_default().push(item);
    }
    result
}
impl Evidence {
    fn parts(self, coverage: bool) -> Result<Vec<(Map, String, Vec<Part>)>, String> {
        let mut components = group(self.component, |c| &c.mukey);
        let mut restrictions = group(self.corestrictions, |c| &c.cokey);
        let mut textures = group(self.chtexturegrp, |t| &t.chkey);
        let mut fragments = group(self.chfrags, |f| &f.chkey);
        let mut horizons = group(self.chorizon, |l| &l.cokey);
        let mut result = vec![];
        for m in self.mapunit {
            let area = self
                .legend
                .iter()
                .find(|l| l.lkey == m.lkey)
                .ok_or("missing legend")?
                .areasymbol
                .clone();
            let mut units = vec![];
            for c in components.remove(&m.mukey).unwrap_or_default() {
                let mut layers = horizons.remove(&c.cokey).unwrap_or_default();
                layers.sort_by_key(|h| (h.hzdept_r, h.hzdepb_r, h.chkey.clone()));
                let mut signals = Reasons::new();
                let mut ceiling = None;
                let first = layers.iter().filter_map(|l| l.hzdept_r).min();
                for l in &mut layers {
                    let t = textures.remove(&l.chkey).unwrap_or_default();
                    if coverage {
                        coverage::horizon(l, first, &t, &mut signals, &mut ceiling);
                    }
                    let mut rv = t.iter().filter(|x| x.rvindicator.as_deref() == Some("Yes"));
                    l.texture = match (rv.next(), rv.next()) {
                        (Some(x), None) => x.texture.clone(),
                        (None, None) if t.len() == 1 => t[0].texture.clone(),
                        _ => None,
                    };
                    l.volume = fragments
                        .remove(&l.chkey)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|f| f.fragvol_r)
                        .sum();
                }
                let mut contacts = restrictions.remove(&c.cokey).unwrap_or_default();
                contacts.sort_by_key(|r| r.corestrictkey.clone());
                let mut part = Part {
                    area: area.clone(),
                    name: c.compname.as_deref().unwrap_or("").trim().to_lowercase(),
                    restrictions: contacts,
                    c,
                    layers,
                    contact: ceiling,
                    signals,
                    boundary: None,
                    material: "",
                    issues: Reasons::new(),
                };
                part.material = if coverage {
                    part.coverage_class()
                } else {
                    part.classify()
                };
                units.push(part);
            }
            units.sort_by_key(|p| {
                (
                    std::cmp::Reverse(p.c.comppct_r),
                    p.c.cokey.len(),
                    p.c.cokey.clone(),
                )
            });
            result.push((m, area, units));
        }
        if !components.is_empty()
            || !horizons.is_empty()
            || !restrictions.is_empty()
            || !textures.is_empty()
            || !fragments.is_empty()
        {
            return Err("orphan survey evidence".into());
        }
        Ok(result)
    }
}

#[pyclass]
pub struct SurveyCatalog {
    pool: Pool,
    sealed: bool,
    coverage: bool,
    seen: BTreeSet<String>,
}
fn decode(text: &str) -> PyResult<Evidence> {
    serde_json::from_str(text).map_err(|e| PyValueError::new_err(e.to_string()))
}

#[pymethods]
impl SurveyCatalog {
    #[new]
    fn new() -> Self {
        Self {
            pool: Pool::default(),
            sealed: false,
            coverage: false,
            seen: BTreeSet::new(),
        }
    }
    #[staticmethod]
    fn continental() -> Self {
        Self {
            coverage: true,
            ..Self::new()
        }
    }
    #[getter]
    fn policy(&self) -> &'static str {
        if self.coverage {
            "rock-mineral-v2"
        } else {
            "rock-mineral-v1"
        }
    }
    fn unmapped(&self) -> PyResult<String> {
        if !self.sealed || !self.coverage {
            return Err(PyValueError::new_err("requires a frozen coverage catalog"));
        }
        let m = Map {
            mukey: "unmapped".into(),
            muname: "Unmapped".into(),
            lkey: String::new(),
        };
        Ok(self
            .complete(m, String::new(), vec![])
            .map_err(PyValueError::new_err)?
            .to_string())
    }
    fn add(&mut self, py: Python<'_>, records: &str) -> PyResult<()> {
        if self.sealed {
            return Err(PyValueError::new_err("catalog sealed"));
        }
        py.allow_threads(|| {
            for line in records.lines() {
                for (m, _, parts) in decode(line)?
                    .parts(self.coverage)
                    .map_err(PyValueError::new_err)?
                {
                    if !self.seen.insert(m.mukey) {
                        return Err(PyValueError::new_err("duplicate catalog unit"));
                    }
                    for p in parts {
                        self.pool.add(p);
                    }
                }
            }
            Ok(())
        })
    }
    fn freeze(&mut self, py: Python<'_>) -> usize {
        py.allow_threads(|| {
            self.pool.rank();
            self.sealed = true;
            self.seen.len()
        })
    }
    fn derive(&self, py: Python<'_>, records: &str) -> PyResult<String> {
        if !self.sealed {
            return Err(PyValueError::new_err("catalog is not frozen"));
        }
        py.allow_threads(|| {
            let mut results = BTreeMap::new();
            for line in records.lines() {
                for (m, area, parts) in decode(line)?
                    .parts(self.coverage)
                    .map_err(PyValueError::new_err)?
                {
                    if results.contains_key(&m.mukey) {
                        return Err(PyValueError::new_err("duplicate requested unit"));
                    }
                    let key = m.mukey.clone();
                    let unit = if self.coverage {
                        self.complete(m, area, parts)
                            .map_err(PyValueError::new_err)?
                    } else {
                        self.resolve(m, area, parts)
                    };
                    results.insert(key, unit);
                }
            }
            serde_json::to_string(&results).map_err(|e| PyValueError::new_err(e.to_string()))
        })
    }
}

impl SurveyCatalog {
    fn resolve(&self, m: Map, area: String, mut parts: Vec<Part>) -> Value {
        let mut issues = Reasons::new();
        let sum = parts.iter().filter_map(|p| p.c.comppct_r).sum::<i32>();
        if sum != 100
            || parts
                .iter()
                .any(|p| p.c.comppct_r.is_none_or(|s| !(0..=100).contains(&s)))
        {
            issues.insert("incomplete_shares");
        }
        let mut rock = 0;
        let mut profiles = vec![];
        let mut log = vec![];
        for p in &mut parts {
            let mut entry = json!({"cokey":p.c.cokey,"pct":p.c.comppct_r,"material":p.material,
                "contact_cm":p.contact,"boundary_um_s":p.boundary,"restrictions":p.restrictions,
                "chkeys":p.layers.iter().map(|h|&h.chkey).collect::<Vec<_>>()});
            if p.c.comppct_r.unwrap_or(0) > 0 {
                entry["issues"] = json!(p.issues);
                // A lone buried signal disqualifies that soil profile. It has
                // no effect on surface exposure of a different component.
                let excluded_buried = p.material == "mineral"
                    && p.contact.is_some_and(|d| d > 0)
                    && p.issues.len() == 1
                    && p.issues.contains("contact_disagreement");
                if !excluded_buried {
                    issues.extend(&p.issues);
                }
                if !p.issues.is_empty() {
                    entry["excluded"] = json!("geology");
                }
                match p.material {
                    "outcrop" => rock += p.c.comppct_r.unwrap(),
                    "mineral" if p.issues.is_empty() => {
                        if p.layers.iter().any(|h| {
                            h.sandtotal_r.is_none()
                                || h.claytotal_r.is_none()
                                || h.sandvf_r.is_none()
                                || h.ksat_r.is_none()
                                || h.wthirdbar_r.is_none()
                                || h.wfifteenbar_r.is_none()
                                || h.dbthirdbar_r.is_none()
                                || h.cec7_r.is_none()
                                || h.om_r.is_none()
                        }) {
                            if let Some((d, scope)) = self.pool.donor(p, false) {
                                let copied = p.fill(d);
                                if !copied.is_empty() {
                                    entry["completion"] = json!({"scope":scope,"mukey":d.c.mukey,"cokey":d.c.cokey,"rows":copied});
                                }
                            }
                        }
                        match p.profile() {
                            Err(e) => entry["excluded"] = json!(e),
                            Ok(Profile { value, estimates }) => {
                                if !estimates.is_empty() {
                                    entry["estimates"] = json!(estimates);
                                }
                                profiles.push((p.c.comppct_r.unwrap(), p.c.cokey.clone(), value));
                            }
                        }
                    }
                    "mineral" | "no_horizons" => (),
                    other => {
                        issues.insert(other);
                    }
                }
            }
            log.push(entry);
        }
        let local = profiles.first().map(|(_, k, _)| k.clone());
        for (p, entry) in parts.iter_mut().zip(&mut log) {
            if p.material != "no_horizons"
                || p.c.comppct_r.unwrap_or(0) <= 0
                || !p.issues.is_empty()
            {
                continue;
            }
            if let Some(id) = &local {
                entry["substitute"] = json!({"scope":"in_unit","cokey":id});
            } else if let Some((d, scope)) = self.pool.donor(p, true) {
                entry["substitute"] = json!({"scope":scope,"cokey":d.c.cokey,"mukey":d.c.mukey});
                if matches!(scope, "survey_center" | "national_center") {
                    issues.insert("low_confidence");
                }
                p.layers = d.layers.clone();
                let offset = p.layers[0].hzdept_r.unwrap();
                for h in &mut p.layers {
                    h.hzdept_r = h.hzdept_r.map(|x| x - offset);
                    h.hzdepb_r = h.hzdepb_r.map(|x| x - offset);
                }
                match p.profile() {
                    Ok(x) => profiles.push((p.c.comppct_r.unwrap(), p.c.cokey.clone(), x.value)),
                    Err(e) => entry["excluded"] = json!(e),
                }
            } else {
                issues.insert("unresolved_mineral");
            }
        }
        profiles.sort_by_key(|(s, k, _)| (std::cmp::Reverse(*s), k.len(), k.clone()));
        let mut mineral = Value::Null;
        let mut leader = None;
        if let Some((share, k, base)) = profiles.first() {
            if profiles
                .iter()
                .any(|(s, _, value)| s == share && value != base)
            {
                issues.insert("leading_tie");
            } else {
                mineral = base.clone();
                mineral["name"] = json!(m.muname);
                leader = Some(k);
            }
        } else if rock < 100 {
            issues.insert("no_usable_profile");
        }
        let status = if issues.is_empty() {
            "candidate"
        } else {
            "review"
        };
        json!({"mukey":m.mukey,"areasymbol":area,"status":status,"reasons":issues,
            "rock_pct":rock,"total_pct":sum,"leader":leader,"mineral":mineral,"components":log})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn reference() -> Value {
        let base = json!({"cokey":"3","chkey":"4","hzname":"A","desgnmaster":"A","hzdept_r":0,"hzdepb_r":15,"ksat_r":10.,"wthirdbar_r":21.,"wfifteenbar_r":6.,"claytotal_r":20.,"sandtotal_r":40.,"sandvf_r":10.,"sieveno10_r":100.,"dbthirdbar_r":1.25,"om_r":5.,"cec7_r":15.});
        let mut second = base.clone();
        second["chkey"] = json!("5");
        second["hzdept_r"] = json!(15);
        second["hzdepb_r"] = json!(33);
        json!({"mapunit":[{"mukey":"1","lkey":"2","muname":"Example"}],"legend":[{"areasymbol":"AA123","lkey":"2"}],
          "component":[{"mukey":"1","cokey":"3","compname":"Example","compkind":"Series","comppct_r":100}],
          "chorizon":[base,second],"corestrictions":[],"chfrags":[],
          "chtexturegrp":[{"chkey":"4","texture":"L","rvindicator":"Yes"}]})
    }
    fn resolve(value: Value) -> Value {
        let (m, area, p) = serde_json::from_value::<Evidence>(value)
            .unwrap()
            .parts(false)
            .unwrap()
            .pop()
            .unwrap();
        SurveyCatalog::new().resolve(m, area, p)
    }
    #[test]
    fn native_threshold_and_zero() {
        for k in [
            0.,
            f64::from_bits(2f64.to_bits() - 1),
            2.,
            f64::from_bits(2f64.to_bits() + 1),
        ] {
            let mut t = reference();
            t["chorizon"][1]["ksat_r"] = json!(k);
            let r = resolve(t);
            let soil = &r["mineral"];
            assert_eq!(r["status"], "candidate");
            assert_eq!(
                soil["layers"].as_array().unwrap().len(),
                if k < 2. { 1 } else { 2 }
            );
            assert_eq!(
                soil["bottom_boundary"]["conductivity_mm_h"],
                if k < 2. { k * 3.6 } else { 0.10 }
            );
            assert_eq!(soil["layers"][0]["bottom_mm"], 150);
        }
        let mut t = reference();
        t["chorizon"][0]["ksat_r"] = json!(0);
        assert_eq!(resolve(t)["mineral"]["layers"][0]["vertical_ksat_mm_h"], 0.);
    }
    #[test]
    fn rock_is_never_a_texture_default() {
        let mut t = reference();
        t["component"][0]["compname"] = json!("Rock outcrop");
        t["chorizon"] =
            json!([{"cokey":"3","chkey":"4","desgnmaster":"R","hzdept_r":0,"hzdepb_r":152}]);
        assert_eq!(resolve(t.clone())["status"], "review");
        t["corestrictions"] =
            json!([{"cokey":"3","corestrictkey":"6","reskind":"Lithic bedrock","resdept_r":0}]);
        let r = resolve(t);
        assert_eq!(r["rock_pct"], 100);
        assert_eq!(r["status"], "candidate");
        assert!(r["mineral"].is_null());
    }
    #[test]
    fn buried_contact_measured_zero_or_unknown() {
        let mut t = reference();
        let bed = &mut t["chorizon"][1];
        bed["desgnmaster"] = json!("R");
        bed["ksat_r"] = Value::Null;
        t["corestrictions"] =
            json!([{"cokey":"3","corestrictkey":"6","reskind":"Lithic bedrock","resdept_r":15}]);
        assert_eq!(resolve(t.clone())["status"], "review");
        t["chorizon"][1]["ksat_r"] = json!(0.);
        let r = resolve(t);
        assert_eq!(r["mineral"]["layers"].as_array().unwrap().len(), 1);
        assert_eq!(r["mineral"]["bottom_boundary"]["conductivity_mm_h"], 0.);
    }
    #[test]
    fn mineral_only_pedotransfer() {
        for bd in [json!(1.25), Value::Null] {
            let mut t = reference();
            let h = &mut t["chorizon"][0];
            h["dbthirdbar_r"] = bd.clone();
            h["ksat_r"] = Value::Null;
            let r = resolve(t.clone());
            assert_eq!(
                r["components"][0]["estimates"][0]["rosetta"],
                if bd.is_null() { "H2" } else { "H3" }
            );
            assert_eq!(r["mineral"]["layers"][0]["prepared_fc_m3_m3"], 0.21);
            t["chorizon"][0]["sandtotal_r"] = Value::Null;
            assert!(resolve(t)["mineral"].is_null());
        }
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::*;
    #[test]
    fn higher_taxon_is_not_a_series_match() {
        let source = json!({"mapunit":[{"mukey":"1","lkey":"2","muname":"Unit"}],"legend":[{"areasymbol":"AA123","lkey":"2"}],
        "component":[{"mukey":"1","cokey":"3","compname":"Entisols","compkind":"Taxon above family","comppct_r":100}],
        "chorizon":[],"corestrictions":[],"chtexturegrp":[],"chfrags":[]});
        let make = || {
            serde_json::from_value::<Evidence>(source.clone())
                .unwrap()
                .parts(false)
                .unwrap()
                .pop()
                .unwrap()
                .2
                .pop()
                .unwrap()
        };
        let mut pool = Pool::default();
        let mut d = make();
        d.c.cokey = "4".into();
        pool.by_name.insert("entisols".into(), vec![d]);
        assert!(pool.donor(&make(), true).is_none());
    }
}

#[cfg(test)]
mod coverage_tests;
