//! Fixed donor universe. Candidate frequencies are independent of request grouping.
use super::*;
#[derive(Default)]
pub(super) struct Pool {
    pub(super) by_name: HashMap<String, Vec<Part>>,
    centers: HashMap<String, (String, usize)>,
}
fn measures(p: &Part) -> Option<[f64; 6]> {
    let mut x = [0.; 6];
    x[5] = p.layers.first()?.kffact.as_ref()?.parse().ok()?;
    for h in &p.layers {
        let dz = f64::from(h.hzdepb_r? - h.hzdept_r?);
        x[0] += dz;
        x[1] += dz * h.wthirdbar_r?;
        x[2] += dz * h.wfifteenbar_r?;
        x[3] += dz * (1. - h.dbthirdbar_r? / 2.65) * (1. - h.volume? / 100.);
        x[4] += dz * h.ksat_r?;
    }
    x[4] /= x[0];
    Some(x)
}
impl Pool {
    pub(super) fn add(&mut self, p: Part) {
        // Apply RS1 donor eligibility before ranking either series or survey centers.
        if p.c.compkind.as_deref() != Some("Series")
            || p.material != "mineral"
            || !p.issues.is_empty()
            || p.c.comppct_r.unwrap_or(0) <= 0
        {
            return;
        }
        if p.layers
            .first()
            .is_none_or(|l| l.sandvf_r > l.sandtotal_r || l.sandvf_r.is_some_and(|x| x < 0.))
        {
            return;
        }
        if p.layers.iter().any(|l| {
            l.om_r.is_none()
                || l.kffact
                    .as_deref()
                    .and_then(|s| s.parse::<f64>().ok())
                    .is_none()
                || l.sandtotal_r.is_none()
                || l.sandvf_r.is_none()
                || l.ksat_r.is_none()
                || l.dbthirdbar_r.is_none()
                || l.wthirdbar_r.is_none()
                || l.wfifteenbar_r.is_none()
                || l.sieveno10_r.is_none()
        }) {
            return;
        }
        if p.profile().is_ok() {
            self.by_name.entry(p.name.clone()).or_default().push(p);
        }
    }
    pub(super) fn rank(&mut self) {
        type Ranked<'a> = (&'a str, usize, &'a str, [f64; 6], usize);
        let mut areas: HashMap<&str, Vec<Ranked<'_>>> = HashMap::new();
        for (name, items) in &self.by_name {
            for (i, p) in items.iter().enumerate() {
                if let Some(x) = measures(p) {
                    areas
                        .entry(&p.area)
                        .or_default()
                        .push((name, i, &p.c.cokey, x, 0));
                }
            }
        }
        for (area, mut group) in areas {
            let last = group.len() - 1;
            for j in 0..6 {
                group.sort_unstable_by(|a, b| a.3[j].total_cmp(&b.3[j]));
                let mut rank = 0;
                for i in 0..group.len() {
                    if i > 0 && group[i].3[j] != group[i - 1].3[j] {
                        rank = i;
                    }
                    group[i].4 += (2 * rank).abs_diff(last);
                }
            }
            let winner = group.iter().min_by_key(|x| (x.4, x.2.len(), x.2)).unwrap();
            self.centers
                .insert(area.into(), (winner.0.into(), winner.1));
        }
    }
    pub(super) fn donor(&self, p: &Part, allow_center: bool) -> Option<(&Part, &'static str)> {
        // A shared taxonomic label (for example Entisols) is not a series.
        if let Some(items) = self
            .by_name
            .get(&p.name)
            .filter(|_| p.c.compkind.as_deref() == Some("Series"))
        {
            for local in [true, false] {
                let mut groups = HashMap::<String, (usize, &Part)>::new();
                for d in items.iter().filter(|d| {
                    (d.area == p.area) == local
                        && d.c.cokey != p.c.cokey
                        && d.c.compkind.as_deref() == Some("Series")
                }) {
                    if !p.layers.is_empty() && !compatible(&p.layers, &d.layers) {
                        continue;
                    }
                    let entry = groups.entry(template(d)).or_insert((0, d));
                    entry.0 += 1;
                    if (d.c.cokey.len(), &d.c.cokey) < (entry.1.c.cokey.len(), &entry.1.c.cokey) {
                        entry.1 = d;
                    }
                }
                if let Some((_, d)) = groups
                    .into_values()
                    .min_by_key(|(n, d)| (std::cmp::Reverse(*n), d.c.cokey.len(), &d.c.cokey))
                {
                    return Some((
                        d,
                        if local {
                            "local_series"
                        } else {
                            "external_series"
                        },
                    ));
                }
            }
        }
        if !allow_center {
            return None;
        }
        self.center(&p.area)
    }
    pub(super) fn center(&self, area: &str) -> Option<(&Part, &'static str)> {
        if let Some((name, i)) = self.centers.get(area) {
            return Some((&self.by_name[name][*i], "survey_center"));
        }
        self.by_name
            .get("rothican")?
            .iter()
            .find(|d| d.c.mukey == "349503" && d.c.cokey == "29012380")
            .map(|d| (d, "national_center"))
    }
}

fn compatible(a: &[Layer], b: &[Layer]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(r, d)| {
            let same = |x: Option<f64>, y: Option<f64>| x.is_none() || x == y;
            r.hzdepb_r.unwrap() - r.hzdept_r.unwrap() == d.hzdepb_r.unwrap() - d.hzdept_r.unwrap()
                && same(r.sandtotal_r, d.sandtotal_r)
                && same(r.claytotal_r, d.claytotal_r)
                && same(r.silttotal_r, d.silttotal_r)
        })
}
fn template(p: &Part) -> String {
    let mut key = String::new();
    for l in &p.layers {
        key.push_str(&format!(
            "{:?}",
            [
                f64::from(l.hzdepb_r.unwrap() - l.hzdept_r.unwrap()),
                l.sandtotal_r.unwrap(),
                l.claytotal_r.unwrap(),
                l.dbthirdbar_r.unwrap(),
                l.ksat_r.unwrap(),
                l.wthirdbar_r.unwrap(),
                l.wfifteenbar_r.unwrap(),
                l.volume.unwrap()
            ]
        ));
    }
    key
}
