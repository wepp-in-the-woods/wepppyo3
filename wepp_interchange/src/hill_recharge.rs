// Immutable Forest-RS GW2 contract (6dcb3050). Registry includes the count.
pub const PRODUCER: &str = "wepp-forest-rs/interval-recharge-v1";
pub const ENCODING: &str = "forest-si-scaled-i64-recharge-f64-v1";
pub const REGISTRY: &[u8] = include_bytes!("recharge_registry.bin");
pub const SCHEMA_HASH: [u8; 32] = [
    38, 3, 195, 246, 210, 227, 156, 165, 236, 223, 76, 38, 150, 77, 239, 5, 177, 41, 172, 87, 223,
    112, 108, 22, 219, 7, 134, 13, 9, 156, 95, 70,
];
pub const REGISTRY_HASH: [u8; 32] = [
    248, 247, 86, 204, 37, 165, 247, 238, 145, 132, 224, 34, 84, 2, 179, 48, 243, 183, 41, 100, 42,
    5, 195, 3, 3, 138, 61, 44, 5, 54, 233, 224,
];

use super::*;
use pyo3::{prelude::*, types::PyDict};
use std::path::PathBuf;

#[pyfunction]
pub(crate) fn recharge_capabilities(py: Python<'_>) -> PyResult<PyObject> {
    let profile = PyDict::new_bound(py);
    profile.set_item("major", 3)?;
    profile.set_item("minor", 0)?;
    profile.set_item("producer", PRODUCER)?;
    profile.set_item("day_minor", 0)?;
    let schemas = PyDict::new_bound(py);
    schemas.set_item("projection", "wepp-forest-hill-recharge-v1")?;
    let roles = PyDict::new_bound(py);
    roles.set_item("hbp_read_profiles", vec![profile])?;
    roles.set_item("recharge_schemas", schemas)?;
    Ok(roles.into())
}

#[derive(Default)]
struct Columns {
    date: Vec<String>,
    kind: Vec<u8>,
    surface: Vec<f64>,
    lateral: Vec<f64>,
    tile: Vec<f64>,
    recharge: Vec<f64>,
    mass: Vec<f64>,
    classes: Vec<[f64; 5]>,
}

fn depth(c: &mut Cursor<'_>) -> Result<f64, &'static str> {
    let x = c.i64()?;
    if x < 0 {
        return Err("negative daily amount");
    }
    Ok(scaled_i64(x))
}

fn day<'a>(
    payload: &'a [u8],
    e: &DirectoryEntry,
    ofes: u32,
    prev: &[u8],
    out: &mut Columns,
) -> Result<&'a [u8], &'static str> {
    let mut c = Cursor::new(payload, 0);
    if (c.u32()?, c.i32()?, c.u16()?, c.u8()?)
        != (
            e.sim_year_index,
            e.calendar_year,
            e.julian_day,
            e.event_kind,
        )
        || c.u16()? != 0
        || c.u16()? != 25
        || e.event_kind > 2
    {
        return Err("invalid HBP 3.0 day key, version, kind or state count");
    }
    let mut row = HbpRow::default();
    if e.event_kind == 2 {
        if c.f64()? < 0. || c.f64()? < 0. || c.f64()? < 0. {
            return Err("negative event scalar");
        }
        depth(&mut c)?;
        row.runvol = depth(&mut c)?;
    }
    if e.event_kind > 0 {
        depth(&mut c)?;
        row.sbrunv = depth(&mut c)?;
        depth(&mut c)?;
        row.drrunv = depth(&mut c)?;
        if e.event_kind == 1 && row.sbrunv + row.drrunv == 0. {
            return Err("empty SUBEVENT");
        }
    }
    let mut classes = [0.; 5];
    if e.event_kind == 2 {
        row.peakro = c.f64()?;
        if row.peakro < 0. {
            return Err("negative peak");
        }
        row.tdet = depth(&mut c)?;
        row.tdep = depth(&mut c)?;
        let mut concentrations = [0.; 5];
        if c.u32()? != 5 {
            return Err("expected five concentrations");
        }
        for x in &mut concentrations {
            *x = c.f64()?;
        }
        if c.u32()? != 5 {
            return Err("expected five fractions");
        }
        for _ in 0..5 {
            if c.f64()? < 0. {
                return Err("negative fraction");
            }
        }
        classes = read_intervals(&mut c, &row, &concentrations)?;
    }
    let recharge = c.f64()?;
    if recharge < 0. {
        return Err("negative bottom_drainage_m3");
    }
    let snapshot = &payload[c.pos..];
    for &id in REQUIRED_STATE_IDS.iter().filter(|&&n| n != 300) {
        let (flag, repr, unit, rank, _) = expected_state_schema(id).unwrap();
        let count = ofes * if rank == 1 { 1 } else { 10 };
        if c.u16()? != id
            || c.u32()? != 5 + 4 * u32::from(rank) + 8 * count
            || (c.u8()?, c.u8()?, c.u16()?, c.u8()?) != (flag, repr, unit, rank)
            || c.u32()? != ofes
            || (rank == 2 && c.u32()? != 10)
        {
            return Err("expected ordered HBP 3.0 snapshots with exact axes");
        }
        if id == 1 {
            for _ in 0..count {
                if !(1..=10).contains(&c.i64()?) {
                    return Err("invalid layer count");
                }
            }
        } else if repr == 2 {
            for _ in 0..count {
                if c.f64()? < 0. {
                    return Err("negative snapshot value");
                }
            }
        } else {
            c.raw(count as usize * 8)?;
        }
    }
    if c.pos != payload.len() {
        return Err("unexpected bytes after recharge snapshots");
    }
    if e.julian_day == 366 && !is_leap_year(e.calendar_year) {
        if e.event_kind != 0 || recharge != 0. || snapshot != prev {
            return Err("invalid common-year padding");
        }
    } else {
        let year = e.calendar_year;
        let (month, d) = julian_to_calendar(year, e.julian_day.into(), None);
        out.date.push(format!("{year:04}-{month:02}-{d:02}"));
        out.kind.push(e.event_kind);
        out.surface.push(row.runvol);
        out.lateral.push(row.sbrunv);
        out.tile.push(row.drrunv);
        out.recharge.push(recharge);
        out.mass.push(classes.iter().sum());
        out.classes.push(classes);
    }
    Ok(snapshot)
}

fn decode(data: &[u8], path: &Path, hill: u32) -> Result<Columns, InterchangeError> {
    let layout = parse_profile(data, path, true)?;
    let actual = layout.metadata.hillslope_id;
    if hill != actual {
        return Err(parse_error(
            path,
            format!("expected hill {hill}, found {actual}"),
        ));
    }
    let mut cols = Columns::default();
    for (block, entries) in layout
        .payload_blocks
        .iter()
        .zip(layout.entries.chunks_exact(366))
    {
        let stored = &data[block.stored_block_offset..][..block.stored_block_length];
        if crc32c(stored) != block.stored_block_crc32c {
            return Err(parse_error(path, "stored block CRC mismatch"));
        }
        let mut decoder = ZlibDecoder::new(stored);
        let mut raw = Vec::new();
        decoder
            .by_ref()
            .take(block.raw_block_length as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|e| parse_error(path, e.to_string()))?;
        if decoder.total_in() != stored.len() as u64
            || raw.len() != block.raw_block_length
            || crc32c(&raw) != block.raw_block_crc32c
        {
            return Err(parse_error(path, "invalid annual data or CRC"));
        }
        let mut prev = &[][..];
        for e in entries {
            let EntryPayload::SchemaV2 {
                raw_payload_offset,
                raw_payload_length,
                raw_payload_crc32c,
                ..
            } = e.payload
            else {
                unreachable!()
            };
            let slice = &raw[raw_payload_offset..][..raw_payload_length];
            let context = |msg: &str| {
                parse_error(
                    path,
                    format!("hill {hill}, {}-{:03} {msg}", e.calendar_year, e.julian_day),
                )
            };
            if crc32c(slice) != raw_payload_crc32c {
                return Err(context("day CRC mismatch"));
            }
            prev = day(slice, e, layout.nofe, prev, &mut cols).map_err(context)?;
        }
    }
    Ok(cols)
}

fn project(py: Python<'_>, data: &[u8], path: &Path, hill: u32) -> PyResult<PyObject> {
    let c = py
        .allow_threads(|| decode(data, path, hill))
        .map_err(crate::to_py_err)?;
    let result = PyDict::new_bound(py);
    result.set_item("hillslope_id", vec![hill; c.date.len()])?;
    result.set_item("date", c.date)?;
    result.set_item("kind", c.kind)?;
    result.set_item("surface_m3", c.surface)?;
    result.set_item("lateral_m3", c.lateral)?;
    result.set_item("tile_m3", c.tile)?;
    result.set_item("bottom_drainage_m3", c.recharge)?;
    result.set_item("sediment_kg", c.mass)?;
    result.set_item("class_kg", c.classes)?;
    Ok(result.into())
}
#[pyfunction]
pub(crate) fn read_recharge_hbp(
    py: Python<'_>,
    path: PathBuf,
    hillslope_id: u32,
) -> PyResult<PyObject> {
    if path.file_name() != Some(format!("H{hillslope_id}.hbp").as_ref()) {
        return Err(pyo3::exceptions::PyValueError::new_err(format!(
            "{} expected H{hillslope_id}.hbp",
            path.display()
        )));
    }
    let data = std::fs::read(&path)?;
    project(py, &data, &path, hillslope_id)
}

#[pyfunction]
pub(crate) fn read_recharge_hbp_bytes(
    py: Python<'_>,
    data: &[u8],
    hillslope_id: u32,
) -> PyResult<PyObject> {
    project(
        py,
        data,
        Path::new(&format!("H{hillslope_id}.hbp")),
        hillslope_id,
    )
}
