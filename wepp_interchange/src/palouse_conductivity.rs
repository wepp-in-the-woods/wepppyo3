//! Effective conductivity in mm/h for the surface of a generated SSURGO profile.
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

// Bottom depth (mm), sand (%), clay (%), CEC (meq/100 g).
type Horizon = (f64, f64, f64, f64);

fn estimate(surface: &[Horizon]) -> Result<f64, &'static str> {
    let (mut previous, mut sand, mut clay, mut cec) = (0.0, 0.0, 0.0, 0.0);
    for &(depth, s, c, e) in surface {
        if !depth.is_finite() || depth <= previous || depth > 200.0 {
            return Err("Expected increasing surface horizon depths through 200 mm");
        }
        if !(0.0..=100.0).contains(&s) || !(0.0..=100.0).contains(&c) || !e.is_finite() || e < 0.0 {
            return Err("Invalid SSURGO surface texture or CEC");
        }
        let fraction = (depth - previous) / 200.0;
        sand += fraction * s;
        clay += fraction * c;
        cec += fraction * e;
        previous = depth;
    }
    if previous != 200.0 {
        return Err("Generated SSURGO soil requires a 200 mm horizon boundary");
    }
    // WEPP-Forest scon.for, non-rangeland upper two model layers.
    let k = if clay <= 40.0 {
        -0.265 + 0.0086 * sand.powf(1.8) + 11.46 * cec.max(1.0).powf(-0.75)
    } else {
        0.0066 * (244.0 / clay).exp()
    };
    Ok(k.max(0.2))
}

#[pyfunction]
pub fn palouse_surface_conductivity(
    surface: Vec<Horizon>,
    source_mm_h: f64,
    tillage: &str,
) -> PyResult<f64> {
    if !source_mm_h.is_finite() || source_mm_h < 0.0 {
        return Err(PyValueError::new_err("Invalid SSURGO conductivity (mm/h)"));
    }
    let k = estimate(&surface).map_err(PyValueError::new_err)?;
    match tillage {
        "conventional" => Ok(k),
        "mulch" => Ok((source_mm_h + k) / 2.0),
        _ => Err(PyValueError::new_err(
            "Expected conventional or mulch tillage",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_branches_floor_and_depth_weighting() {
        let split = [(50., 10., 10., 2.), (200., 50., 50., 6.)];
        let homogeneous = [(200., 40., 40., 5.)];
        assert_eq!(estimate(&split), estimate(&homogeneous));
        assert_eq!(estimate(&[(200., 0., 40., 0.)]), Ok(11.195));
        assert_eq!(estimate(&[(200., 0., 99., 10.)]), Ok(0.2));
        assert!(
            (estimate(&[(200., 0., 50., 10.)]).unwrap() - 0.0066 * 4.88_f64.exp()).abs() < 1e-10
        );
        assert!(estimate(&[(100., 20., 40., 5.)]).is_err());
    }
}
