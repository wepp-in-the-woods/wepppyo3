//! SSURGO compatibility with wepppy/soils/ssurgo/ssurgo.py and horizon_mixin.py.
//! Input order is the cached ranking followed by cumulative depth order.
use super::Result;
use rosetta_ptf::Model;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct Horizon {
    desgnmaster: Option<String>,
    hzdepb_r: Option<f64>,
    sandtotal_r: Option<f64>,
    claytotal_r: Option<f64>,
    om_r: Option<f64>,
    cec7_r: Option<f64>,
    sandvf_r: Option<f64>,
    sieveno10_r: Option<f64>,
    fraggt10_r: Option<f64>,
    frag3to10_r: Option<f64>,
    ksat_r: Option<f64>,
    dbthirdbar_r: Option<f64>,
    wthirdbar_r: Option<f64>,
    wfifteenbar_r: Option<f64>,
    estimate: Option<Estimate>,
}

#[derive(Deserialize)]
struct Estimate {
    fc: f64,
    wp: f64,
    ks: f64,
}

impl Estimate {
    fn predict(sand: f64, silt: f64, clay: f64, survey_bd: Option<f64>) -> Result<Self> {
        // The density derived for the profile is not an H3 observation.
        let prediction = match survey_bd {
            Some(bd) => Model::H3.predict(&[sand, silt, clay, bd]),
            None => Model::H2.predict(&[sand, silt, clay]),
        }
        .map_err(|e| format!("Rosetta prediction failed: {e}"))?;
        Ok(Self {
            fc: prediction.fc,
            wp: prediction.wp,
            ks: prediction.ks,
        })
    }
}

#[derive(Serialize)]
pub struct Derived {
    pub(super) sandtotal_r: f64,
    pub(super) claytotal_r: f64,
    pub(super) om_r: f64,
    pub(super) cec7_r: f64,
    pub(super) sandvf_r: f64,
    pub(super) dbthirdbar_r: f64,
    pub(super) smr: f64,
    pub(super) anisotropy: f64,
    pub(super) field_cap: Option<f64>,
    pub(super) wilt_pt: Option<f64>,
    pub(super) ksat_r: Option<f64>,
    pub(super) interrill: f64,
    pub(super) rill: f64,
    pub(super) shear: f64,
    pub(super) valid: bool,
    pub(super) needs_estimate: bool,
    pub(super) estimated_fc: bool,
    pub(super) estimated_wp: bool,
}

#[derive(Serialize)]
pub struct Selection {
    pub(super) index: usize,
    pub(super) rows: Vec<Derived>,
    pub(super) restriction: Option<usize>,
    pub(super) bed_ksat: Option<f64>,
    pub(super) count: usize,
}

fn erodibility(sand: f64, clay: f64, om: f64, vfs: f64) -> (f64, f64, f64) {
    if sand == 0. || clay == 0. || om == 0. || vfs == 0. {
        return (0., 0., 0.);
    }
    if sand >= 30. {
        let vfs = vfs.min(40.);
        let om = if om < 0.35 { 1.36 } else { om };
        (
            2728000. + 192100. * vfs,
            0.00197 + 0.00030 * vfs + 0.03863 * (-1.84 * om).exp(),
            2.67 + 0.065 * clay.min(42.) - 0.058 * vfs,
        )
    } else {
        let clay = clay.max(10.);
        (
            6054000. - 55130. * clay,
            0.0069 + 0.134 * (-0.20 * clay).exp(),
            3.5,
        )
    }
}

fn pair(fc: f64, wp: f64) -> bool {
    wp >= 0. && wp <= fc && fc <= 1.
}

impl Horizon {
    fn derive(self) -> Result<Derived> {
        // Existing SSURGO material defaults and retention policy.
        let sand = self.sandtotal_r.unwrap_or(66.8);
        let clay = self.claytotal_r.unwrap_or(7.);
        let om = self.om_r.unwrap_or(7.);
        let cec = self.cec7_r.unwrap_or(11.3);
        let vfs = self.sandvf_r.unwrap_or(10.);
        let silt = 100. - sand - clay;
        if sand < 0. || clay < 0. || silt < 0. {
            return Err("invalid SSURGO texture".into());
        }
        let organic = self.desgnmaster.as_deref().unwrap_or("O").starts_with('O');
        let large = self.fraggt10_r.unwrap_or(0.) + self.frag3to10_r.unwrap_or(0.);
        let rock = match self.sieveno10_r {
            Some(passing) if !organic => (100. - large) / 100. * (100. - passing) + large,
            _ => 55.5,
        };
        let bd = self.dbthirdbar_r.unwrap_or_else(|| {
            (sand * 1.6 + silt * 1.4 + clay * 1.2 + (100. - sand - silt - clay) * 1.4) / 100.
        });
        let valid = !organic && self.hzdepb_r.is_some() && sand > 0. && clay > 0. && cec > 0.;
        let convert = |v: f64| 0.01 * v / (1. - rock.min(50.) / 100.);
        let mut fc = self.wthirdbar_r.map(convert);
        let mut wp = self.wfifteenbar_r.map(convert);
        let mut ks = self.ksat_r;
        let mut estimated_fc = fc.is_none();
        let mut estimated_wp = wp.is_none();
        if valid && (ks.is_none() || !fc.zip(wp).is_some_and(|(f, w)| pair(f, w))) {
            // Continue accepting explicit API 1 estimates from older callers.
            let e = match self.estimate {
                Some(e) => e,
                None => Estimate::predict(sand, silt, clay, self.dbthirdbar_r)?,
            };
            // 1 micrometer/s = 8.64 cm/day.
            ks = ks.or(Some(e.ks / 8.64));
            fc = fc.or(Some(e.fc));
            wp = wp.or(Some(e.wp));
            if !pair(fc.unwrap(), wp.unwrap()) {
                estimated_fc = true;
                estimated_wp = true;
                fc = Some(e.fc);
                wp = Some(e.wp);
            }
            if !pair(fc.unwrap(), wp.unwrap()) {
                return Err("invalid Rosetta retention pair".into());
            }
        }
        let (interrill, rill, shear) = erodibility(sand, clay, om, vfs);
        Ok(Derived {
            sandtotal_r: sand,
            claytotal_r: clay,
            om_r: om,
            cec7_r: cec,
            sandvf_r: vfs,
            dbthirdbar_r: bd,
            smr: rock,
            anisotropy: if self.hzdepb_r.is_some_and(|d| d > 50.) {
                1.
            } else {
                10.
            },
            field_cap: fc,
            wilt_pt: wp,
            ksat_r: ks,
            interrill,
            rill,
            shear,
            valid,
            needs_estimate: false,
            estimated_fc,
            estimated_wp,
        })
    }
}

pub fn derive(components: Vec<Vec<Horizon>>) -> Result<Option<Selection>> {
    for (index, layers) in components.into_iter().enumerate() {
        let rows = layers
            .into_iter()
            .map(Horizon::derive)
            .collect::<Result<Vec<_>>>()?;
        let mut count = 0;
        let mut restriction = None;
        let mut minimum = f64::INFINITY;
        for (i, h) in rows.iter().enumerate().filter(|(_, h)| h.valid) {
            if let Some(k) = h.ksat_r {
                minimum = minimum.min(k);
                if count > 0 && k < 2. {
                    restriction = Some(i);
                    break;
                }
            }
            count += 1;
        }
        if count > 0 {
            return Ok(Some(Selection {
                index,
                rows,
                restriction,
                bed_ksat: restriction.map(|_| minimum),
                count,
            }));
        }
    }
    Ok(None)
}
