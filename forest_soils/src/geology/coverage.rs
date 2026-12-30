//! Offline rock-mineral-v2. Resolve material before allowing any soil estimates.
use super::*;

pub(super) fn horizon(
    l: &Layer,
    first: Option<i32>,
    textures: &[Texture],
    signals: &mut Reasons,
    ceiling: &mut Option<i32>,
) {
    let name = l
        .hzname
        .as_deref()
        .unwrap_or("")
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_digit());
    let mut evidence = Reasons::new();
    if l.desgnmaster.as_deref() == Some("R") {
        evidence.insert("master_R");
    }
    if name.starts_with('R') {
        evidence.insert("hzname_R");
    }
    if name.starts_with("Cr") {
        evidence.insert("weathered_Cr");
    }
    for t in textures {
        let description = t.texdesc.as_deref().unwrap_or("").to_ascii_lowercase();
        match description.trim() {
            "bedrock" | "unweathered bedrock" => {
                evidence.insert("bedrock_description");
            }
            "weathered bedrock" => {
                evidence.insert("weathered_description");
            }
            "rubble" | "rubble land" | "talus" if l.hzdept_r == Some(0) || first.is_none() => {
                signals.insert("rubble_description");
            }
            _ => (),
        }
        let upper = t.texture.as_deref().unwrap_or("").to_ascii_uppercase();
        let code = upper.trim();
        match code {
            "BR" | "UWB" => {
                evidence.insert("bedrock_texture");
            }
            "WB" => {
                evidence.insert("weathered_texture");
            }
            _ if !code.is_empty()
                && code.split_whitespace().all(|v| {
                    matches!(v, "FRAG" | "ST" | "CB" | "BY" | "GR" | "FL" | "CN" | "CH")
                })
                && (l.hzdept_r == Some(0) || first.is_none()) =>
            {
                signals.insert("fragment_only");
            }
            _ => (),
        }
    }
    if evidence.is_empty() {
        return;
    }
    match l.hzdept_r {
        Some(d) if d > 0 => {
            *ceiling = (*ceiling).into_iter().chain([d]).min();
        }
        Some(0) => signals.extend(evidence),
        None if first.is_none() => {
            signals.insert("assumed_surface");
            signals.extend(evidence);
        }
        _ => {
            signals.insert("uncertain_depth");
        }
    }
}

impl Part {
    pub(super) fn coverage_class(&mut self) -> &'static str {
        for raw in [
            Some(self.name.as_str()),
            self.c.compkind.as_deref(),
            self.c.localphase.as_deref(),
            self.c.otherph.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            let text = raw.to_lowercase();
            if text.contains("substratum") || text.contains("buried") || text.contains("no outcrop")
            {
                continue;
            }
            if text.contains("outcrop")
                || text.contains("rock land")
                || text.contains("lava flow")
                || text.contains("exposed bedrock")
                || matches!(text.as_str(), "rock" | "bedrock" | "bedrock escarpment")
            {
                self.signals.insert("rock_identity");
            }
            if text.contains("rubble")
                || text
                    .split(|c: char| !c.is_alphabetic())
                    .any(|w| matches!(w, "talus" | "scree"))
            {
                self.signals.insert("rubble_identity");
            }
        }
        for r in &self.restrictions {
            if r.resdept_r == Some(0) {
                match r.reskind.as_deref() {
                    Some("Lithic bedrock") => {
                        self.signals.insert("lithic_zero");
                    }
                    Some("Paralithic bedrock" | "Densic bedrock") => {
                        self.signals.insert("weathered_zero");
                    }
                    _ => (),
                }
            }
        }
        let geological = self.signals.iter().any(|s| {
            matches!(
                *s,
                "bedrock_description"
                    | "weathered_description"
                    | "lithic_zero"
                    | "weathered_zero"
                    | "master_R"
                    | "hzname_R"
                    | "weathered_Cr"
                    | "bedrock_texture"
                    | "weathered_texture"
            )
        });
        let rubble = self.signals.contains("rubble_identity")
            || self.signals.contains("rubble_description")
            || self.signals.contains("fragment_only");
        let rock = self.signals.contains("rock_identity");
        for l in &mut self.layers {
            if l.desgnmaster.is_none() {
                if let Some(code) = l
                    .hzname
                    .as_deref()
                    .and_then(|n| {
                        n.trim_start_matches(|c: char| c.is_ascii_digit())
                            .chars()
                            .next()
                    })
                    .filter(|c| matches!(c, 'A' | 'B' | 'C' | 'E' | 'O' | 'H'))
                {
                    l.desgnmaster = Some(code.to_string());
                    self.issues.insert("inferred_master");
                }
            }
        }
        let class = self.classify();
        if self.signals.contains("uncertain_depth") {
            self.issues.insert("uncertain_depth");
        }
        if rock || geological || rubble {
            if (rubble && (geological || rock))
                || self.contact.is_some_and(|d| d > 0)
                || class == "mineral"
            {
                self.issues.insert("surface_conflict");
            }
            return if geological || (rock && !rubble) {
                "outcrop"
            } else {
                "rubble"
            };
        }
        if self.contact.is_some_and(|d| d > 0) && self.boundary.is_none() {
            self.issues.insert("missing_contact_k");
        }
        class
    }
}

// Minimax midpoint of the unknown effective sealed fraction in [0,1].
// Keep both source fractions. Neither is a mineral fragment percentage.
const RUBBLE_ARMOR: f64 = 0.5;
const UNKNOWN_K_MM_H: f64 = 0.10;

fn eligible(p: &mut Part, pool: &Pool, row: &mut Value) -> Result<Value, &'static str> {
    if p.layers.iter().any(|h| {
        [
            h.sandtotal_r,
            h.claytotal_r,
            h.sandvf_r,
            h.ksat_r,
            h.wthirdbar_r,
            h.wfifteenbar_r,
            h.dbthirdbar_r,
            h.cec7_r,
            h.om_r,
        ]
        .contains(&None)
    }) {
        if let Some((d, scope)) = pool.donor(p, false) {
            let fields = p.fill(d);
            if !fields.is_empty() {
                row["completion"] =
                    json!({"scope":scope,"mukey":d.c.mukey,"cokey":d.c.cokey,"rows":fields});
            }
        }
    }
    if p.issues.contains("missing_contact_k") {
        p.boundary = Some(UNKNOWN_K_MM_H / 3.6);
    }
    let Profile { value, estimates } = p.profile()?;
    if !estimates.is_empty() {
        row["estimates"] = json!(estimates);
    }
    if !value["soil_albedo"]
        .as_f64()
        .is_some_and(|v| (0. ..=1.).contains(&v))
        || value["critical_shear_pa"].as_f64().is_none_or(|s| s < 0.)
    {
        return Err("invalid_property");
    }
    Ok(value)
}

fn substitute(
    pool: &Pool,
    area: &str,
    recipient: Option<&Part>,
) -> Result<(Value, Value), &'static str> {
    let (d, scope) = recipient
        .filter(|p| matches!(p.material, "mineral" | "no_horizons"))
        .and_then(|p| pool.donor(p, true))
        .or_else(|| pool.center(area))
        .ok_or("missing frozen coverage donor")?;
    let mut base = d.profile()?.value;
    let offset = d.layers[0].hzdept_r.unwrap() * 10;
    let layers = base["layers"].as_array_mut().unwrap();
    for l in layers.iter_mut() {
        l["bottom_mm"] = json!(l["bottom_mm"].as_i64().unwrap() - i64::from(offset));
    }
    let mut k = UNKNOWN_K_MM_H;
    if let Some(p) = recipient {
        if let Some(depth) = p.contact.filter(|&depth| depth > 0) {
            let mm = i64::from(depth) * 10;
            let end = layers
                .iter()
                .position(|l| l["bottom_mm"].as_i64().unwrap() >= mm)
                .unwrap_or(layers.len() - 1);
            layers.truncate(end + 1);
            layers[end]["bottom_mm"] = json!(mm);
            if let Some(v) = p.boundary.filter(|&v| v >= 0.) {
                k = v * 3.6;
            }
        }
    }
    base["bottom_boundary"]["conductivity_mm_h"] = json!(k);
    let donor = json!({"scope":scope,"mukey":d.c.mukey,"cokey":d.c.cokey,"recipient":recipient.map(|p|&p.c.cokey)});
    Ok((base, donor))
}

impl SurveyCatalog {
    pub(super) fn complete(
        &self,
        m: Map,
        area: String,
        mut parts: Vec<Part>,
    ) -> Result<Value, &'static str> {
        let mut reasons = Reasons::new();
        let reported = |p: &Part| p.c.comppct_r.filter(|s| (0..=100).contains(s));
        let known = parts.iter().filter_map(reported).sum::<i32>();
        let missing = parts.iter().filter(|p| reported(p).is_none()).count();
        let residual = f64::from((100 - known).max(0));
        if known != 100 || missing > 0 {
            reasons.insert("incomplete_shares");
        }
        if parts.is_empty() {
            reasons.insert("no_components");
        }
        // SSURGO percentages are whole points. Use the minimum reporting
        // increment only for unquantified exposure when shares are already full.
        let trace = |p: &Part| {
            known >= 100 && reported(p).is_none() && matches!(p.material, "outcrop" | "rubble")
        };
        let traces = parts.iter().filter(|p| trace(p)).count();
        if traces > 0 {
            reasons.insert("trace_exposure");
        }
        let scale = 100. / (f64::from(known) + traces as f64).max(100.);
        let share = |p: &Part| match reported(p) {
            Some(v) => f64::from(v) * scale,
            None if trace(p) => scale,
            None => residual / missing as f64,
        };
        parts.sort_by(|a, b| {
            share(b)
                .total_cmp(&share(a))
                .then(a.c.cokey.len().cmp(&b.c.cokey.len()))
                .then(a.c.cokey.cmp(&b.c.cokey))
        });
        let (mut rock, mut rubble) = (0., 0.);
        let mut log = vec![];
        let mut mineral = Value::Null;
        let mut leader = None;
        let mut best = 0.;
        for p in &mut parts {
            let pct = share(p);
            let mut row = json!({"cokey":p.c.cokey,"pct":p.c.comppct_r,"effective_pct":pct,"material":p.material,"contact_cm":p.contact,
                "boundary_um_s":p.boundary,"restrictions":p.restrictions,"signals":p.signals,"issues":p.issues,
                "chkeys":p.layers.iter().map(|h|&h.chkey).collect::<Vec<_>>()});
            if pct > 0. {
                reasons.extend(&p.issues);
                match p.material {
                    "outcrop" => rock += pct,
                    "rubble" => {
                        rubble += pct;
                        reasons.insert("rubble_proxy");
                    }
                    "mineral" => match eligible(p, &self.pool, &mut row) {
                        Ok(profile) => {
                            if mineral.is_null() {
                                best = pct;
                                leader = Some(p.c.cokey.clone());
                                mineral = profile;
                                if row.get("completion").is_some() {
                                    reasons.insert("field_donor");
                                }
                                if row.get("estimates").is_some() {
                                    reasons.insert("estimated_fields");
                                }
                            } else if best == pct {
                                reasons.insert("leading_tie");
                            }
                        }
                        Err(e) => {
                            row["excluded"] = json!(e);
                            reasons.insert(e);
                        }
                    },
                    other => {
                        row["excluded"] = json!(other);
                        reasons.insert(other);
                    }
                }
            }
            log.push(row);
        }
        if leader.is_some()
            && parts
                .iter()
                .any(|p| share(p) >= best && Some(&p.c.cokey) != leader.as_ref())
        {
            reasons.insert("competing_component");
        }
        let unidentified = if missing == 0 { residual } else { 0. };
        if unidentified == 0.
            && parts
                .iter()
                .all(|p| share(p) == 0. || p.material == "outcrop")
        {
            rock = 100.;
        }
        let effective = rock + RUBBLE_ARMOR * rubble;
        let mut donor = Value::Null;
        if effective < 100. && mineral.is_null() {
            let recipient = parts.iter().find(|p| {
                share(p) > 0.
                    && matches!(
                        p.material,
                        "mineral"
                            | "no_horizons"
                            | "interval_review"
                            | "material_review"
                            | "organic"
                            | "unknown"
                    )
            });
            (mineral, donor) = substitute(&self.pool, &area, recipient)?;
            reasons.insert("profile_proxy");
        }
        if !mineral.is_null() {
            mineral["name"] = json!(m.muname);
        }
        Ok(
            json!({"mukey":m.mukey,"areasymbol":area,"policy":self.policy(),"status":"candidate","reasons":reasons,
            "confidence":if reasons.is_empty(){"survey"}else{"review"},"rock_pct":effective,"bedrock_pct":rock,"rubble_pct":rubble,
            "rubble_armor":RUBBLE_ARMOR,"unidentified_pct":unidentified,"total_pct":100,"reported_pct":known,"leader":leader,
            "substitute":donor,"mineral":mineral,"components":log}),
        )
    }
}
