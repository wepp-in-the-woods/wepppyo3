//! Only bounded mineral intervals can enter the existing native hydraulic preparation.
use super::*;
pub(super) struct Profile {
    pub value: Value,
    pub estimates: Vec<Value>,
}
impl Part {
    pub(super) fn fill(&mut self, d: &Part) -> Vec<Value> {
        let mut log = vec![];
        for (l, src) in self.layers.iter_mut().zip(&d.layers) {
            let mut fields = vec![];
            macro_rules! borrow {
                ($($k:ident),*)=>{$(if l.$k.is_none() && src.$k.is_some(){l.$k=src.$k;fields.push(stringify!($k));})*};
            }
            borrow!(
                sandtotal_r,
                silttotal_r,
                claytotal_r,
                sandvf_r,
                dbthirdbar_r,
                om_r,
                cec7_r,
                wthirdbar_r,
                wfifteenbar_r,
                ksat_r
            );
            if !fields.is_empty() {
                log.push(json!({"recipient":l.chkey,"from":src.chkey,"fields":fields}));
            }
        }
        log
    }
    pub(super) fn profile(&self) -> Result<Profile, &'static str> {
        let mut input = vec![];
        for l in &self.layers {
            let sand = l.sandtotal_r.ok_or("texture")?;
            let clay = l.claytotal_r.ok_or("texture")?;
            if sand <= 0. || clay <= 0. || sand + clay > 100. || l.sandvf_r.is_none() {
                return Err("texture");
            }
            if l.sieveno10_r.is_none_or(|v| !(0. ..=100.).contains(&v))
                || l.volume.is_none_or(|v| !(0. ..=100.).contains(&v))
            {
                return Err("fragment_basis");
            }
            if l.dbthirdbar_r.is_some_and(|d| d <= 0. || d >= 2.65)
                || l.cec7_r.is_some_and(|c| c <= 0.)
                || l.ksat_r.is_some_and(|k| k < 0.)
                || l.om_r.is_some_and(|x| !(0. ..=100.).contains(&x))
            {
                return Err("invalid_property");
            }
            if let (Some(w), Some(f)) = (l.wfifteenbar_r, l.wthirdbar_r) {
                if w < 0. || f < w || f > 100. {
                    return Err("retention");
                }
            }
            input.push(
                serde_json::from_value(serde_json::to_value(l).unwrap()).map_err(|_| "layer")?,
            );
        }
        let selection = survey::derive(vec![input])
            .map_err(|_| "hydraulic_estimate")?
            .ok_or("no_mineral")?;
        let mut out = vec![];
        let mut estimates = vec![];
        let mut top = None;
        for (l, h) in self
            .layers
            .iter()
            .zip(&selection.rows)
            .take(selection.count)
        {
            let f = h.field_cap.ok_or("retention")?;
            let w = h.wilt_pt.ok_or("retention")?;
            let pore = 1. - h.dbthirdbar_r / 2.65;
            if f > pore
                || f < w
                || w < 0.
                || !(0. ..=100.).contains(&h.smr)
                || l.wthirdbar_r
                    .is_some_and(|x| x / 100. > pore * (1. - l.volume.unwrap() / 100.))
            {
                return Err("pore_space");
            }
            if (h.estimated_fc && l.wthirdbar_r.is_some())
                || (h.estimated_wp && l.wfifteenbar_r.is_some())
            {
                return Err("retention_conflict");
            }
            if h.estimated_fc
                || h.estimated_wp
                || l.ksat_r.is_none()
                || l.cec7_r.is_none()
                || l.om_r.is_none()
                || l.dbthirdbar_r.is_none()
            {
                estimates.push(json!({"chkey":l.chkey,"rosetta":if l.dbthirdbar_r.is_some(){"H3"}else{"H2"},
                    "fc":h.estimated_fc,"wp":h.estimated_wp,"k":l.ksat_r.is_none(),"cec_default":l.cec7_r.is_none(),
                    "om_default":l.om_r.is_none(),"density_default":l.dbthirdbar_r.is_none()}));
            }
            top.get_or_insert(h);
            out.push(json!({"bottom_mm":l.hzdepb_r.unwrap()*10,"fine_earth_bulk_density_g_cm3":h.dbthirdbar_r,
                "vertical_ksat_mm_h":h.ksat_r.ok_or("conductivity")?*3.6,"lateral_to_vertical_ratio":h.anisotropy,
                "prepared_fc_m3_m3":f,"prepared_wp_m3_m3":w,"sand_pct":h.sandtotal_r,"clay_pct":h.claytotal_r,
                "organic_matter_pct":h.om_r,"cec_meq_per_100g":h.cec7_r,"rock_dry_mass_pct":h.smr}));
        }
        let h = top.ok_or("no_mineral")?;
        let k = match selection.bed_ksat.or(self.boundary) {
            Some(k) if k >= 0. => 3.6 * k,
            None if self.contact.is_none() => 0.10,
            _ => return Err("missing_boundary_k"),
        };
        let texture = self.layers[0].texture.as_deref().ok_or("texture_label")?;
        let albedo = self
            .c
            .albedodry_r
            .unwrap_or_else(|| 0.6 / (0.4 * h.om_r).exp());
        Ok(Profile {
            value: json!({"texture":texture,"soil_albedo":albedo,
            "interrill_erodibility_kg_s_m4":h.interrill,"rill_erodibility_s_m":h.rill,"critical_shear_pa":h.shear,"layers":out,
            "bottom_boundary":{"enabled":1,"thickness_mm":10000.,"conductivity_mm_h":k}}),
            estimates,
        })
    }
}
