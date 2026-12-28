#![allow(clippy::cloned_ref_to_slice_refs)]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::len_zero)]
#![allow(clippy::manual_is_multiple_of)]
#![allow(clippy::manual_range_contains)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::type_complexity)]
#![allow(clippy::useless_conversion)]
#![allow(clippy::wrong_self_convention)]
#![allow(dead_code)]
#![allow(unused_assignments)]

use std::path::PathBuf;
use std::time::Instant;

use pyo3::exceptions::{PyIOError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

mod ag_fields;
mod arrays;
mod arrow_support;
mod ashpost;
mod ashpost_stats;
mod calendar;
mod catalog;
mod chan_peak;
mod chanwb;
mod chemistry;
mod chnwb;
mod ebe;
mod errors;
mod floats;
mod hill_ebe;
mod hill_element;
mod hill_hbp;
mod hill_loss;
mod hill_pass;
mod hill_pass_combine;
mod hill_soil;
mod hill_wat;
mod hillslope_watbal;
mod loss;
mod mofe;
mod palouse_conductivity;
mod parquet;
mod pass;
mod pass_components;
mod schema;
mod soil;
mod soil_anisotropy;
mod tc_out;
mod totalwatsed;
mod totalwatsed_schema;

use crate::errors::InterchangeError;
use crate::schema::VersionInfo;

#[pyfunction]
#[pyo3(signature = (input_root, output_dir, manifest, recurrence, hydrology_path=None, wat_path=None, ash_wepp_ids=None, field_metadata=None, pass_path=None))]
fn ashpost_to_parquet(
    py: Python<'_>,
    input_root: String,
    output_dir: String,
    manifest: Vec<ashpost::ManifestEntry>,
    recurrence: Vec<u32>,
    hydrology_path: Option<String>,
    wat_path: Option<String>,
    ash_wepp_ids: Option<Vec<i64>>,
    field_metadata: Option<ashpost::Metadata>,
    pass_path: Option<String>,
) -> PyResult<PyObject> {
    // Retain the legacy keyword without interpreting WAT as PASS.
    let _ = wat_path;
    let result = PyDict::new_bound(py);
    if manifest.is_empty() {
        result.set_item("input_rows", 0)?;
        result.set_item("rows_written", PyDict::new_bound(py))?;
        for name in [
            "return_periods",
            "cum_return_periods",
            "burn_class_return_periods",
        ] {
            result.set_item(name, py.None())?;
        }
        return Ok(result.into_py(py));
    }
    let (products, stats) = py.allow_threads(|| {
        let products = ashpost::aggregate(
            std::path::Path::new(&input_root),
            &manifest,
            hydrology_path.as_deref(),
            pass_path.as_deref(),
            &ash_wepp_ids.unwrap_or_default(),
        )?;
        let stats = ashpost_stats::calculate(&products, &recurrence)?;
        ashpost::write(
            &products,
            std::path::Path::new(&output_dir),
            &field_metadata.unwrap_or_default(),
        )?;
        Ok::<_, pyo3::PyErr>((products, stats))
    })?;
    result.set_item("input_rows", products.input_rows)?;
    let counts = PyDict::new_bound(py);
    for table in &products.tables {
        counts.set_item(table.name, table.rows.len())?;
    }
    result.set_item("rows_written", counts)?;
    let daily = &products.tables[2];
    let original = daily.index("Streamflow_orig (mm)")?;
    let corrected = daily.index("Streamflow_ash_corr (mm)")?;
    let mut count = 0;
    let mut max_overage = 0.0_f64;
    let mut samples = Vec::new();
    for row in &daily.rows {
        if row[corrected] > row[original] {
            count += 1;
            max_overage = max_overage.max(row[corrected] - row[original]);
            if samples.len() < 5 {
                samples.push((row[1] as u16, row[2] as u16, row[original], row[corrected]));
            }
        }
    }
    if count > 0 {
        let warning = PyDict::new_bound(py);
        warning.set_item("count", count)?;
        warning.set_item("max_overage_mm", max_overage)?;
        warning.set_item("samples", samples)?;
        result.set_item("streamflow_exceedance", warning)?;
    }
    stats.add_to(py, &result)?;
    Ok(result.into_py(py))
}

#[pyfunction]
fn hillslope_watbal_wepp_ids(py: Python<'_>, wat_path: String) -> PyResult<Vec<i64>> {
    py.allow_threads(|| hillslope_watbal::wepp_ids(std::path::Path::new(&wat_path)))
}

#[pyfunction]
#[pyo3(signature = (wat_path, output_path, topaz_by_wepp_id, pandas_metadata=None))]
fn hillslope_watbal_to_parquet(
    py: Python<'_>,
    wat_path: String,
    output_path: String,
    topaz_by_wepp_id: std::collections::HashMap<i64, i64>,
    pandas_metadata: Option<String>,
) -> PyResult<PyObject> {
    let (input_rows, rows_written, ofe_keys) = py.allow_threads(|| {
        hillslope_watbal::produce(
            std::path::Path::new(&wat_path),
            std::path::Path::new(&output_path),
            &topaz_by_wepp_id,
            pandas_metadata.as_deref(),
        )
    })?;
    let result = PyDict::new_bound(py);
    result.set_item("input_rows", input_rows)?;
    result.set_item("rows_written", rows_written)?;
    result.set_item("ofe_keys", ofe_keys)?;
    Ok(result.into_py(py))
}

#[pyfunction]
fn roads_pass_geometry(path: String) -> PyResult<(f64, String)> {
    hill_pass_combine::pass_modeled_area(PathBuf::from(path).as_path()).map_err(to_py_err)
}

#[pyfunction]
fn roads_wat_geometry(
    py: Python<'_>,
    path: String,
    ids: Vec<i64>,
) -> PyResult<Vec<(i64, Vec<(i64, f64)>)>> {
    py.allow_threads(|| totalwatsed::roads::areas(PathBuf::from(path).as_path(), ids))
        .map_err(to_py_err)
}

#[pyfunction]
#[pyo3(signature = (pass_path, sources, output_path, accounting_path, gwstorage, bfcoeff, dscoeff, version_major, version_minor, pandas_metadata=None))]
fn roads_water_to_parquet(
    py: Python<'_>,
    pass_path: String,
    sources: Vec<totalwatsed::roads::WaterSource>,
    output_path: String,
    accounting_path: String,
    gwstorage: f64,
    bfcoeff: f64,
    dscoeff: f64,
    version_major: u32,
    version_minor: u32,
    pandas_metadata: Option<String>,
) -> PyResult<usize> {
    py.allow_threads(|| {
        totalwatsed::roads::produce(
            PathBuf::from(pass_path).as_path(),
            &sources,
            PathBuf::from(output_path).as_path(),
            PathBuf::from(accounting_path).as_path(),
            gwstorage,
            bfcoeff,
            dscoeff,
            &VersionInfo::new(version_major, version_minor),
            pandas_metadata.as_deref(),
        )
    })
    .map(|s| s.rows_written)
    .map_err(to_py_err)
}

#[pyfunction]
#[pyo3(signature = (pass_path, wat_path, output_path, gwstorage, bfcoeff, dscoeff, version_major, version_minor, soil_path=None, element_path=None, wepp_ids=None, ash_inputs=None, pandas_metadata=None))]
fn totalwatsed3_to_parquet(
    py: Python<'_>,
    pass_path: String,
    wat_path: String,
    output_path: String,
    gwstorage: f64,
    bfcoeff: f64,
    dscoeff: f64,
    version_major: u32,
    version_minor: u32,
    soil_path: Option<String>,
    element_path: Option<String>,
    wepp_ids: Option<Vec<i64>>,
    ash_inputs: Option<Vec<totalwatsed::AshInput>>,
    pandas_metadata: Option<String>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let pass = PathBuf::from(pass_path);
    let wat = PathBuf::from(wat_path);
    let output = PathBuf::from(output_path);
    let soil = soil_path.map(PathBuf::from);
    let element = element_path.map(PathBuf::from);
    let start = Instant::now();
    let summary = py
        .allow_threads(|| {
            totalwatsed::produce(
                &pass,
                &wat,
                &output,
                gwstorage,
                bfcoeff,
                dscoeff,
                &version,
                soil.as_deref(),
                element.as_deref(),
                wepp_ids,
                &ash_inputs.unwrap_or_default(),
                pandas_metadata.as_deref(),
            )
        })
        .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (ebe_path, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, legacy_element_id=None, chan_path=None, chunk_rows=None, compression="snappy"))]
fn watershed_ebe_to_parquet(
    ebe_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    legacy_element_id: Option<i32>,
    chan_path: Option<String>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let ebe_path = PathBuf::from(ebe_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);
    let chan_path = chan_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = ebe::watershed_ebe_to_parquet(
        &ebe_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
        legacy_element_id,
        chan_path.as_deref(),
        chunk_rows,
    )
    .map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(build_summary_dict(
        elapsed_ms,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (pass_path))]
fn watershed_pass_cli_hint(pass_path: String) -> Option<String> {
    pass::watershed_pass_cli_hint(&PathBuf::from(pass_path))
}

#[pyfunction]
#[pyo3(signature = (chanwb_path, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, chunk_rows=None, compression="snappy"))]
fn watershed_chanwb_to_parquet(
    chanwb_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let chanwb_path = PathBuf::from(chanwb_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = chanwb::watershed_chanwb_to_parquet(
        &chanwb_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
        chunk_rows,
    )
    .map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(build_summary_dict(
        elapsed_ms,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (chnwb_path, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, chunk_rows=None, compression="snappy"))]
fn watershed_chnwb_to_parquet(
    chnwb_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let chnwb_path = PathBuf::from(chnwb_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = chnwb::watershed_chnwb_to_parquet(
        &chnwb_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
        chunk_rows,
    )
    .map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(build_summary_dict(
        elapsed_ms,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (pass_path, events_path, metadata_path, version_major, version_minor, cli_calendar_path=None, chunk_rows=None, compression="snappy"))]
fn watershed_pass_to_parquet(
    pass_path: String,
    events_path: String,
    metadata_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let pass_path = PathBuf::from(pass_path);
    let events_path = PathBuf::from(events_path);
    let metadata_path = PathBuf::from(metadata_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let result = pass::watershed_pass_to_parquet(
        &pass_path,
        &events_path,
        &metadata_path,
        cli_calendar_path.as_deref(),
        &version,
        chunk_rows,
    );
    let (event_summary, metadata_summary) = result.map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    let rows_written = event_summary.rows_written + metadata_summary.rows_written;
    let row_groups = event_summary.row_groups + metadata_summary.row_groups;

    let output_paths = vec![
        events_path.display().to_string(),
        metadata_path.display().to_string(),
    ];
    Ok(build_summary_dict(
        elapsed_ms,
        rows_written,
        row_groups,
        version_major,
        output_paths,
    ))
}

#[pyfunction]
#[pyo3(signature = (soil_path, output_path, version_major, version_minor, cli_calendar_path=None, chunk_rows=None, compression="snappy"))]
fn watershed_soil_to_parquet(
    soil_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let soil_path = PathBuf::from(soil_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = soil::watershed_soil_to_parquet(
        &soil_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        chunk_rows,
    )
    .map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(build_summary_dict(
        elapsed_ms,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (loss_path, output_dir, version_major, version_minor, compression="snappy"))]
fn watershed_loss_to_parquet(
    loss_path: String,
    output_dir: String,
    version_major: u32,
    version_minor: u32,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let loss_path = PathBuf::from(loss_path);
    let output_dir = PathBuf::from(output_dir);

    let start = Instant::now();
    let outputs =
        loss::watershed_loss_to_parquet(&loss_path, &output_dir, &version).map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    let rows_written: usize = outputs.summaries.values().map(|s| s.rows_written).sum();
    let row_groups: usize = outputs.summaries.values().map(|s| s.row_groups).sum();

    let mut output_paths = outputs
        .paths
        .values()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>();
    output_paths.sort();

    Ok(build_summary_dict(
        elapsed_ms,
        rows_written,
        row_groups,
        version_major,
        output_paths,
    ))
}

#[pyfunction]
#[pyo3(signature = (chan_path, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, chunk_rows=None, compression="snappy"))]
fn watershed_chan_peak_to_parquet(
    chan_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);

    let chan_path = PathBuf::from(chan_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = chan_peak::watershed_chan_peak_to_parquet(
        &chan_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
        chunk_rows,
    )
    .map_err(to_py_err)?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(build_summary_dict(
        elapsed_ms,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (tc_out_path, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, chunk_rows=None, compression="snappy"))]
fn watershed_tc_out_to_parquet(
    tc_out_path: String,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    chunk_rows: Option<usize>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let tc_out_path = PathBuf::from(tc_out_path);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = tc_out::watershed_tc_out_to_parquet(
        &tc_out_path,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
        chunk_rows,
    )
    .map_err(to_py_err)?;

    Ok(build_tc_out_summary_dict(
        start.elapsed().as_millis() as u64,
        &summary,
        version_major,
    ))
}

#[pyfunction]
#[pyo3(signature = (pass_path, version_major, version_minor, cli_calendar_path=None, pass_family=None))]
fn hillslope_pass_to_columns(
    pass_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    pass_family: Option<String>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let pass_path = PathBuf::from(pass_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let pass_family = parse_hillslope_pass_family(pass_family.as_deref())?;
    if matches!(
        pass_family,
        HillslopePassFamily::Hbp | HillslopePassFamily::Auto
    ) && has_invalid_hbp_name(&pass_path)
    {
        return Err(PyValueError::new_err(
            "invalid process HBP name; use H*.hbp (rejecting H*.pass.hbp and H*.pass.dat.hbp)",
        ));
    }

    let columns = match pass_family {
        HillslopePassFamily::LegacyAscii => {
            hill_pass::hillslope_pass_to_columns(&pass_path, cli_calendar_path.as_deref(), &version)
        }
        HillslopePassFamily::Hbp => {
            hill_hbp::hillslope_hbp_to_columns(&pass_path, cli_calendar_path.as_deref(), &version)
        }
        HillslopePassFamily::Auto => {
            if pass_path
                .file_name()
                .and_then(|value| value.to_str())
                .map(|value| value.ends_with(".hbp"))
                .unwrap_or(false)
            {
                hill_hbp::hillslope_hbp_to_columns(
                    &pass_path,
                    cli_calendar_path.as_deref(),
                    &version,
                )
            } else {
                hill_pass::hillslope_pass_to_columns(
                    &pass_path,
                    cli_calendar_path.as_deref(),
                    &version,
                )
            }
        }
    }
    .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HillslopePassFamily {
    Auto,
    LegacyAscii,
    Hbp,
}

fn parse_hillslope_pass_family(value: Option<&str>) -> PyResult<HillslopePassFamily> {
    let Some(raw) = value else {
        return Ok(HillslopePassFamily::Auto);
    };
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "" | "auto" => Ok(HillslopePassFamily::Auto),
        "legacy_ascii" | "legacy" | "pass_dat" | "pass.dat" => Ok(HillslopePassFamily::LegacyAscii),
        "hbp" => Ok(HillslopePassFamily::Hbp),
        _ => Err(PyValueError::new_err(format!(
            "unsupported pass_family '{raw}'; expected one of: auto, legacy_ascii, hbp"
        ))),
    }
}

fn has_invalid_hbp_name(path: &PathBuf) -> bool {
    let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".pass.hbp") || lower.ends_with(".pass.dat.hbp")
}

#[pyfunction]
#[pyo3(signature = (base_pass, road_passes, out_pass, strategy="phase1"))]
fn combine_hillslope_pass_files(
    base_pass: String,
    road_passes: Vec<String>,
    out_pass: String,
    strategy: &str,
) -> PyResult<()> {
    let base_pass = PathBuf::from(base_pass);
    let road_passes = road_passes
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let out_pass = PathBuf::from(out_pass);

    hill_pass_combine::combine_hillslope_pass_files(&base_pass, &road_passes, &out_pass, strategy)
        .map_err(to_py_err)
}

#[pyfunction]
fn ag_fields_hbp_header(path: String) -> PyResult<(String, f64)> {
    let path = std::path::Path::new(&path);
    let shard = hill_hbp::routing::RoutingShard::read(path).map_err(to_py_err)?;
    let (_, mut columns) = shard.decode(path).map_err(to_py_err)?;
    hill_pass_combine::validate_routing_rows(path, &mut columns).map_err(to_py_err)?;
    Ok(shard.header())
}

#[pyfunction]
#[pyo3(signature = (sources, out_pass, target_area_m2, output_climate_token, strategy="ag_fields_v1"))]
fn combine_weighted_hillslope_pass_files(
    sources: Vec<(String, String, f64)>,
    out_pass: String,
    target_area_m2: f64,
    output_climate_token: String,
    strategy: &str,
) -> PyResult<PyObject> {
    let sources = sources
        .into_iter()
        .map(
            |(source_id, pass_path, represented_area_m2)| hill_pass_combine::WeightedPassSource {
                source_id,
                path: PathBuf::from(pass_path),
                represented_area_m2,
            },
        )
        .collect::<Vec<_>>();
    let out_pass = PathBuf::from(out_pass);
    let diagnostics = hill_pass_combine::combine_weighted_hillslope_pass_files(
        &sources,
        &out_pass,
        target_area_m2,
        &output_climate_token,
        strategy,
    )
    .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| diagnostics.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (ebe_path, version_major, version_minor, cli_calendar_path=None, start_year=None))]
fn hillslope_ebe_to_columns(
    ebe_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let ebe_path = PathBuf::from(ebe_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let columns = hill_ebe::hillslope_ebe_to_columns(
        &ebe_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (element_path, version_major, version_minor, start_year=None))]
fn hillslope_element_to_columns(
    element_path: String,
    version_major: u32,
    version_minor: u32,
    start_year: Option<i32>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let element_path = PathBuf::from(element_path);

    let columns = hill_element::hillslope_element_to_columns(&element_path, &version, start_year)
        .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (loss_path, version_major, version_minor))]
fn hillslope_loss_to_columns(
    loss_path: String,
    version_major: u32,
    version_minor: u32,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let loss_path = PathBuf::from(loss_path);

    let columns = hill_loss::hillslope_loss_to_columns(&loss_path, &version).map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (soil_path, version_major, version_minor, cli_calendar_path=None, start_year=None))]
fn hillslope_soil_to_columns(
    soil_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let soil_path = PathBuf::from(soil_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let columns = hill_soil::hillslope_soil_to_columns(
        &soil_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (wat_path, version_major, version_minor, cli_calendar_path=None))]
fn hillslope_wat_to_columns(
    wat_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
) -> PyResult<PyObject> {
    let version = VersionInfo::new(version_major, version_minor);
    let wat_path = PathBuf::from(wat_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let columns =
        hill_wat::hillslope_wat_to_columns(&wat_path, cli_calendar_path.as_deref(), &version)
            .map_err(to_py_err)?;
    Ok(Python::with_gil(|py| columns.into_pydict(py)))
}

#[pyfunction]
#[pyo3(signature = (wat_paths, output_path, version_major, version_minor, cli_calendar_path=None, compression="snappy"))]
fn hillslope_wat_files_to_parquet(
    wat_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let wat_paths = wat_paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_wat::hillslope_wat_files_to_parquet(
        &wat_paths,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
    )
    .map_err(to_py_err)?;

    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (pass_paths, output_path, version_major, version_minor, cli_calendar_path=None, pass_family=None, compression="snappy"))]
fn hillslope_pass_files_to_parquet(
    pass_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    pass_family: Option<String>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let pass_paths = pass_paths
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_pass::hillslope_pass_files_to_parquet(
        &pass_paths,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        pass_family.as_deref(),
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (ebe_paths, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, compression="snappy"))]
fn hillslope_ebe_files_to_parquet(
    ebe_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let ebe_paths = ebe_paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_ebe::hillslope_ebe_files_to_parquet(
        &ebe_paths,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (element_paths, output_path, version_major, version_minor, start_year=None, compression="snappy"))]
fn hillslope_element_files_to_parquet(
    element_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let element_paths = element_paths
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);

    let start = Instant::now();
    let summary = hill_element::hillslope_element_files_to_parquet(
        &element_paths,
        &output_path,
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (loss_paths, output_path, version_major, version_minor, compression="snappy"))]
fn hillslope_loss_files_to_parquet(
    loss_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let loss_paths = loss_paths
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);

    let start = Instant::now();
    let summary = hill_loss::hillslope_loss_files_to_parquet(&loss_paths, &output_path, &version)
        .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (soil_paths, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, compression="snappy"))]
fn hillslope_soil_files_to_parquet(
    soil_paths: Vec<String>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let soil_paths = soil_paths
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_soil::hillslope_soil_files_to_parquet(
        &soil_paths,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, cli_calendar_path=None, pass_family=None, compression="snappy"))]
fn ag_fields_hillslope_pass_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    pass_family: Option<String>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_pass::ag_fields_hillslope_pass_files_to_parquet(
        &sources,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        pass_family.as_deref(),
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, compression="snappy"))]
fn ag_fields_hillslope_ebe_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_ebe::ag_fields_hillslope_ebe_files_to_parquet(
        &sources,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, start_year=None, compression="snappy"))]
fn ag_fields_hillslope_element_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);

    let start = Instant::now();
    let summary = hill_element::ag_fields_hillslope_element_files_to_parquet(
        &sources,
        &output_path,
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, compression="snappy"))]
fn ag_fields_hillslope_loss_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);

    let start = Instant::now();
    let summary =
        hill_loss::ag_fields_hillslope_loss_files_to_parquet(&sources, &output_path, &version)
            .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, cli_calendar_path=None, start_year=None, compression="snappy"))]
fn ag_fields_hillslope_soil_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    start_year: Option<i32>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_soil::ag_fields_hillslope_soil_files_to_parquet(
        &sources,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
        start_year,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (sources, output_path, version_major, version_minor, cli_calendar_path=None, compression="snappy"))]
fn ag_fields_hillslope_wat_files_to_parquet(
    sources: Vec<(String, i32, i32)>,
    output_path: String,
    version_major: u32,
    version_minor: u32,
    cli_calendar_path: Option<String>,
    compression: &str,
) -> PyResult<PyObject> {
    ensure_snappy(compression)?;
    let version = VersionInfo::new(version_major, version_minor);
    let sources = build_ag_fields_sources(sources);
    let output_path = PathBuf::from(output_path);
    let cli_calendar_path = cli_calendar_path.map(PathBuf::from);

    let start = Instant::now();
    let summary = hill_wat::ag_fields_hillslope_wat_files_to_parquet(
        &sources,
        &output_path,
        cli_calendar_path.as_deref(),
        &version,
    )
    .map_err(to_py_err)?;
    Ok(build_summary_dict(
        start.elapsed().as_millis() as u64,
        summary.rows_written,
        summary.row_groups,
        version_major,
        vec![output_path.display().to_string()],
    ))
}

#[pyfunction]
#[pyo3(signature = (base_path))]
fn catalog_scan(py: Python<'_>, base_path: String) -> PyResult<PyObject> {
    let base_path = PathBuf::from(base_path);
    let entries = catalog::catalog_scan(py, &base_path);
    Ok(entries.into_py(py))
}

#[pyfunction]
#[pyo3(signature = (src_fn, dst_fn=None, target_length=50.0, apply_buffer=false, buffer_length=15.0, min_length=10.0, max_ofes=19))]
fn segment_single_ofe_slope(
    src_fn: String,
    dst_fn: Option<String>,
    target_length: f64,
    apply_buffer: bool,
    buffer_length: f64,
    min_length: f64,
    max_ofes: i64,
) -> PyResult<i64> {
    mofe::segment_single_ofe_slope(
        &src_fn,
        dst_fn.as_deref(),
        target_length,
        apply_buffer,
        buffer_length,
        min_length,
        max_ofes,
    )
    .map_err(to_py_err)
}

#[pyfunction]
#[pyo3(signature = (src_fn, breakpoints, dst_fn=None, target_width=None))]
fn segment_single_ofe_slope_at_breakpoints(
    src_fn: String,
    breakpoints: Vec<f64>,
    dst_fn: Option<String>,
    target_width: Option<f64>,
) -> PyResult<i64> {
    mofe::segment_single_ofe_slope_at_breakpoints(
        &src_fn,
        &breakpoints,
        dst_fn.as_deref(),
        target_width,
    )
    .map_err(to_py_err)
}

#[pymodule]
fn wepp_interchange_rust(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(
        palouse_conductivity::palouse_surface_conductivity,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(ag_fields_hbp_header, m)?)?;
    m.add_function(wrap_pyfunction!(hill_hbp::hbp_physical_day_calendar, m)?)?;
    m.add_function(wrap_pyfunction!(hill_hbp::recharge::read_recharge_hbp, m)?)?;
    m.add_function(wrap_pyfunction!(
        hill_hbp::recharge::read_recharge_hbp_bytes,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        hill_hbp::recharge::recharge_capabilities,
        m
    )?)?;

    m.add_function(wrap_pyfunction!(
        soil_anisotropy::soil_anisotropy_values,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(ashpost_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_watbal_wepp_ids, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_watbal_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(totalwatsed3_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(roads_pass_geometry, m)?)?;
    m.add_function(wrap_pyfunction!(roads_wat_geometry, m)?)?;
    m.add_function(wrap_pyfunction!(roads_water_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_pass_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_pass_cli_hint, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_soil_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_loss_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_chan_peak_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_tc_out_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_ebe_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_chanwb_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(watershed_chnwb_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_pass_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(combine_hillslope_pass_files, m)?)?;
    m.add_function(wrap_pyfunction!(combine_weighted_hillslope_pass_files, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_ebe_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_element_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_loss_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_soil_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_wat_to_columns, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_wat_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_pass_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_ebe_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_element_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_loss_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(hillslope_soil_files_to_parquet, m)?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_pass_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_ebe_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_element_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_loss_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_soil_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        ag_fields_hillslope_wat_files_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        chemistry::hillslope_chemistry_to_parquet,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(catalog_scan, m)?)?;
    m.add_function(wrap_pyfunction!(segment_single_ofe_slope, m)?)?;
    m.add_function(wrap_pyfunction!(
        segment_single_ofe_slope_at_breakpoints,
        m
    )?)?;
    Ok(())
}

fn build_tc_out_summary_dict(
    elapsed_ms: u64,
    summary: &tc_out::TcOutWriteSummary,
    schema_version: u32,
) -> PyObject {
    Python::with_gil(|py| {
        let dict = PyDict::new_bound(py);
        dict.set_item("rows_written", summary.rows_written).unwrap();
        dict.set_item("candidate_records", summary.rows_written)
            .unwrap();
        dict.set_item("accepted_records", summary.rows_written)
            .unwrap();
        dict.set_item("rejected_records", 0usize).unwrap();
        dict.set_item("row_groups", summary.row_groups).unwrap();
        dict.set_item("elapsed_ms", elapsed_ms).unwrap();
        dict.set_item("schema_version", schema_version.to_string())
            .unwrap();
        dict.set_item("output_paths", &summary.output_paths)
            .unwrap();
        dict.set_item("outlet_channel", summary.outlet_channel)
            .unwrap();
        dict.into_py(py)
    })
}

fn build_summary_dict(
    elapsed_ms: u64,
    rows_written: usize,
    row_groups: usize,
    schema_version: u32,
    output_paths: Vec<String>,
) -> PyObject {
    Python::with_gil(|py| {
        let dict = PyDict::new_bound(py);
        dict.set_item("rows_written", rows_written).unwrap();
        dict.set_item("candidate_records", rows_written).unwrap();
        dict.set_item("accepted_records", rows_written).unwrap();
        dict.set_item("rejected_records", 0usize).unwrap();
        dict.set_item("row_groups", row_groups).unwrap();
        dict.set_item("elapsed_ms", elapsed_ms).unwrap();
        dict.set_item("schema_version", schema_version.to_string())
            .unwrap();
        dict.set_item("output_paths", output_paths).unwrap();
        dict.into_py(py)
    })
}

fn build_ag_fields_sources(sources: Vec<(String, i32, i32)>) -> Vec<ag_fields::Source> {
    sources
        .into_iter()
        .map(|(path, field_id, sub_field_id)| {
            ag_fields::Source::new(PathBuf::from(path), field_id, sub_field_id)
        })
        .collect()
}

fn ensure_snappy(compression: &str) -> PyResult<()> {
    if compression.eq_ignore_ascii_case("snappy") {
        Ok(())
    } else {
        Err(PyValueError::new_err(format!(
            "Unsupported compression '{compression}'; only 'snappy' is supported"
        )))
    }
}

fn to_py_err(err: InterchangeError) -> PyErr {
    match err {
        InterchangeError::Io { .. } => PyIOError::new_err(err.display_message()),
        InterchangeError::Parse { .. } | InterchangeError::Calendar { .. } => {
            PyValueError::new_err(err.display_message())
        }
        _ => PyRuntimeError::new_err(err.display_message()),
    }
}
