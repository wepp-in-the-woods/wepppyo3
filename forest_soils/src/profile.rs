//! Parse generated V7778 only. No file access or executable policy here.
use super::Result;
use serde::{Deserialize, Serialize};
#[derive(Debug, Serialize)]
pub struct Profile {
    schema: &'static str,
    frost_and_conductivity_adjustment: bool,
    ofes: Vec<Ofe>,
}
#[derive(Debug, Serialize)]
struct Ofe {
    name: String,
    texture: String,
    soil_albedo: f64,
    initial_saturation_fraction: f64,
    interrill_erodibility_kg_s_m4: f64,
    rill_erodibility_s_m: f64,
    critical_shear_pa: f64,
    layers: Vec<Layer>,
    bottom_boundary: Boundary,
}
#[derive(Debug, Serialize, Clone)]
struct Layer {
    bottom_mm: f64,
    fine_earth_bulk_density_g_cm3: f64,
    vertical_ksat_mm_h: f64,
    lateral_to_vertical_ratio: f64,
    prepared_fc_m3_m3: f64,
    prepared_wp_m3_m3: f64,
    sand_pct: f64,
    clay_pct: f64,
    organic_matter_pct: f64,
    cec_meq_per_100g: f64,
    rock_dry_mass_pct: f64,
}
#[derive(Debug, Serialize)]
struct Boundary {
    enabled: u8,
    thickness_mm: f64,
    conductivity_mm_h: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    source: String,
    capacity: usize,
}

fn row<'a>(lines: &mut impl Iterator<Item = &'a str>) -> Result<&'a str> {
    lines.next().ok_or_else(|| "truncated V7778 soil".into())
}
fn num(s: &str) -> Result<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| "expected finite soil value".into())
}
fn numbers<const N: usize>(s: &str) -> Result<[f64; N]> {
    let mut tokens = s.split_whitespace();
    let mut fields = [0.; N];
    for field in &mut fields {
        *field = num(tokens.next().ok_or("short soil row")?)?
    }
    if tokens.next().is_some() {
        return Err("extra soil fields".into());
    }
    Ok(fields)
}
fn flag(x: f64) -> Result<u8> {
    if x == 0. || x == 1. {
        Ok(x as u8)
    } else {
        Err("expected zero or one".into())
    }
}
pub fn inspect(request: Request) -> Result<Profile> {
    let cap = request.capacity;
    if !(1..=23).contains(&cap) {
        return Err("unsupported layer capacity".into());
    }
    let src = request.source;
    if src.contains("WEPPPY_RETENTION_POLICY=") {
        return Err("experimental retention is unsupported".into());
    }
    let mut lines = src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    if num(row(&mut lines)?)? != 7778. {
        return Err("requires generated V7778 soil".into());
    }
    row(&mut lines)?;
    let [n, ks] = numbers(row(&mut lines)?)?;
    if n < 1. || n.fract() != 0. || n > src.len() as f64 {
        return Err("invalid OFE count".into());
    }
    let ksflag = flag(ks)?;
    let mut ofes = Vec::new();
    for _ in 0..n as usize {
        let mut hdr = shlex::split(row(&mut lines)?).ok_or("invalid quoted soil header")?;
        // The generated urban and water templates retain a ninth legacy field.
        if hdr.len() == 9 && matches!(hdr[0].as_str(), "Urban_1" | "water_7778_2") {
            num(&hdr[8])?;
            hdr.pop();
        }
        let [name, texture, count, albedo, sat, ki, kr, shear] = hdr.as_slice() else {
            return Err("invalid V7778 header".into());
        };
        let count = count.parse::<usize>().map_err(|_| "invalid layer count")?;
        if count == 0 || count > cap {
            return Err("invalid layer count or capacity exceeded".into());
        }
        let mut layers = Vec::new();
        for _ in 0..count {
            let [z, bd, k, ratio, fc, wp, sand, clay, om, cec, rfg] = numbers(row(&mut lines)?)?;
            if !(0. <= wp && wp <= fc && fc <= 1.)
                || bd <= 0.
                || k < 0.
                || ratio < 0.
                || !(0. ..=100.).contains(&rfg)
            {
                return Err("invalid V7778 layer properties".into());
            }
            layers.push(Layer {
                bottom_mm: z,
                fine_earth_bulk_density_g_cm3: bd,
                vertical_ksat_mm_h: k,
                lateral_to_vertical_ratio: ratio,
                prepared_fc_m3_m3: fc,
                prepared_wp_m3_m3: wp,
                sand_pct: sand,
                clay_pct: clay,
                organic_matter_pct: om,
                cec_meq_per_100g: cec,
                rock_dry_mass_pct: rfg,
            })
        }
        let [enabled, thickness_mm, conductivity_mm_h] = numbers(row(&mut lines)?)?;
        let ofe = Ofe {
            name: name.clone(),
            texture: texture.clone(),
            soil_albedo: num(albedo)?,
            initial_saturation_fraction: num(sat)?,
            interrill_erodibility_kg_s_m4: num(ki)?,
            rill_erodibility_s_m: num(kr)?,
            critical_shear_pa: num(shear)?,
            layers,
            bottom_boundary: Boundary {
                enabled: flag(enabled)?,
                thickness_mm,
                conductivity_mm_h,
            },
        };
        let mut top = 0.;
        for layer in &ofe.layers {
            if layer.bottom_mm <= top {
                return Err("invalid layer order".into());
            }
            top = layer.bottom_mm;
        }
        ofes.push(ofe);
    }
    if lines.next().is_some() {
        return Err("unexpected trailing V7778 rows".into());
    }
    Ok(Profile {
        schema: "wepp-forest-soil-v1",
        frost_and_conductivity_adjustment: ksflag == 1,
        ofes,
    })
}
