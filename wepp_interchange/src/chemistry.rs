//! Fixed-width Forest WEPP-WQ daily chemistry output (beta 4).
use crate::arrow_support::Chunk;
use crate::parquet::ParquetSink;
use crate::schema::{field_with_meta, schema_with_version, VersionInfo};
use arrow_array::{Array, Date32Array, Float64Array, Int32Array};
use arrow_schema::{DataType, Schema};
use pyo3::{exceptions::PyValueError, prelude::*};
use std::path::Path;
use std::{
    fs::File,
    io::{BufRead, BufReader},
};
use time::{Date, Month};

// ID, source, first year, simulation years, active layers by OFE.
type Source = (i32, String, i32, i32, Vec<usize>);
const FIXED: usize = 59;
const LAYOUT: &str = include_str!("chemistry_layout.txt");

fn header(reader: &mut impl BufRead) -> Result<usize, String> {
    let template: Vec<_> = LAYOUT.lines().collect();
    let mut slots = 0;
    for (i, label) in ["names", "units"].iter().enumerate() {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let tail = line
            .trim_end()
            .strip_prefix(template[2 * i])
            .ok_or_else(|| format!("record {}: unknown {label}", i + 1))?;
        let block = template[2 * i + 1];
        let count = tail.len() / block.len();
        if count == 0 || tail != block.repeat(count) || (i == 1 && slots != count) {
            return Err(format!("record {}: invalid pesticide {label}", i + 1));
        }
        slots = count;
    }
    Ok(slots)
}

// Writer formats 4000/4001. All other numeric fields are surface-only.
fn printed_at_depth(i: usize) -> bool {
    match i {
        5..=11 | 14 | 20 | 21 | 24 => true, // geometry, soil, water and temperature
        26..=31 | 34 | 41 | 42 => true,     // nitrogen
        45..=51 | 56 | 57 => true,          // phosphorus
        FIXED.. => matches!((i - FIXED) % 6, 0 | 3 | 4), // SOC, vertical and lateral
        _ => false,
    }
}

struct Layout {
    ends: Vec<usize>,
    schema: Schema,
}

impl Layout {
    fn new(slots: usize, version: &VersionInfo) -> Self {
        let lines: Vec<_> = LAYOUT.lines().collect();
        let names = lines[0].to_owned() + &lines[1].repeat(slots);
        let units = lines[2].to_owned() + &lines[3].repeat(slots);
        let mut ends = Vec::new();
        let mut fields = vec![
            field_with_meta(
                "wepp_id",
                DataType::Int32,
                None,
                Some("Native hillslope ID"),
            )
            .with_nullable(false),
            field_with_meta(
                "date",
                DataType::Date32,
                None,
                Some("Physical simulation date"),
            )
            .with_nullable(false),
            field_with_meta("ofe_id", DataType::Int32, None, Some("Native OFE number"))
                .with_nullable(false),
            field_with_meta(
                "soil_layer",
                DataType::Int32,
                None,
                Some("Active layer, numbered from the surface"),
            )
            .with_nullable(false),
        ];
        for (i, (name, unit)) in names
            .split_ascii_whitespace()
            .zip(units.split_ascii_whitespace())
            .enumerate()
        {
            ends.push(name.as_ptr() as usize - names.as_ptr() as usize + name.len());
            if i < 5 {
                continue;
            }
            let mut label = name.to_ascii_lowercase().replace('-', "_");
            if i >= FIXED {
                label.push_str(&format!("_{}", 1 + (i - FIXED) / 6));
            }
            let unit = unit.trim_matches('-').trim_matches(['(', ')']);
            fields.push(field_with_meta(
                &label,
                DataType::Float64,
                Some(unit),
                Some(name),
            ));
        }
        Self {
            ends,
            schema: schema_with_version(Schema::new(fields), version),
        }
    }

    fn record(
        &self,
        line: &str,
        slots: usize,
        date: Date,
        ofe: usize,
        layer: usize,
        values: &mut [Vec<Option<f64>>],
    ) -> Result<(), String> {
        let width = FIXED + 6 * slots;
        if !line.is_ascii() || line.trim_end().len() > self.ends[width - 1] {
            return Err("unexpected bytes outside native layout".into());
        }
        let keys = [
            date.year(),
            date.month() as i32,
            date.day() as i32,
            ofe as i32,
            layer as i32,
        ];
        let mut start = 0;
        for (i, &end) in self.ends.iter().enumerate() {
            let cell = &line[start.min(line.len())..end.min(line.len())];
            let token = cell.trim();
            start = end;
            if i < 5 {
                if token.parse::<i32>().ok() != Some(keys[i]) {
                    return Err(format!(
                        "expected {date} OFE {ofe} layer {layer}, key field {} read {token:?}",
                        i + 1
                    ));
                }
                continue;
            }
            let value = if i < width && (layer == 1 || printed_at_depth(i)) {
                if line.len() < end || cell.ends_with(' ') {
                    return Err(format!(
                        "short or misaligned {}",
                        self.schema.field(i - 1).name()
                    ));
                }
                Some(
                    token
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            format!(
                                "invalid {} value {token:?}",
                                self.schema.field(i - 1).name()
                            )
                        })?,
                )
            } else {
                if !token.is_empty() {
                    return Err(format!(
                        "unexpected {} value",
                        self.schema.field(i - 1).name()
                    ));
                }
                None
            };
            values[i - 5].push(value);
        }
        Ok(())
    }
}

fn convert(src: &Source, layout: &Layout, writer: &mut ParquetSink) -> Result<(), String> {
    let (id, path, start, years, layers) = src;
    let mut reader = BufReader::new(File::open(path).map_err(|e| format!("record 1: {e}"))?);
    let slots = header(&mut reader)?;
    if FIXED + 6 * slots > layout.ends.len() {
        return Err("record 1: header changed".into());
    }
    let jan1 = |y| Date::from_calendar_date(y, Month::January, 1).map_err(|e| e.to_string());
    let mut date = jan1(*start)?;
    let stop = jan1(start.checked_add(*years).ok_or("year overflow")?)?;
    if date >= stop || layers.is_empty() || layers.contains(&0) {
        return Err("invalid run extent".into());
    }
    let mut record = 2;
    let mut line = String::new();
    let mut dates = vec![];
    let mut ofes = vec![];
    let mut depths = vec![];
    let mut values = vec![Vec::new(); layout.ends.len() - 5];
    while date < stop {
        for (ofe, count) in layers.iter().enumerate() {
            for layer in 1..=*count {
                record += 1;
                line.clear();
                reader
                    .read_line(&mut line)
                    .map_err(|e| format!("record {record}: {e}"))?;
                layout
                    .record(line.trim_end(), slots, date, ofe + 1, layer, &mut values)
                    .map_err(|e| format!("record {record}: {e}"))?;
                dates.push(date.to_julian_day() - 2440588);
                ofes.push((ofe + 1) as i32);
                depths.push(layer as i32);
            }
        }
        date = date.next_day().ok_or("date overflow")?;
        if dates.len() >= 4096 || date == stop {
            let mut arrays: Vec<Box<dyn Array>> = vec![
                Box::new(Int32Array::from(vec![*id; dates.len()])),
                Box::new(Date32Array::from(std::mem::take(&mut dates))),
                Box::new(Int32Array::from(std::mem::take(&mut ofes))),
                Box::new(Int32Array::from(std::mem::take(&mut depths))),
            ];
            arrays.extend(
                values
                    .iter_mut()
                    .map(|v| Box::new(Float64Array::from(std::mem::take(v))) as Box<dyn Array>),
            );
            writer
                .write_chunk(Chunk::new(arrays))
                .map_err(|e| e.to_string())?;
        }
    }
    if !reader.fill_buf().map_err(|e| e.to_string())?.is_empty() {
        return Err(format!(
            "record {}: unexpected trailing records",
            record + 1
        ));
    }
    Ok(())
}

#[pyfunction(signature = (sources, output, major=1, minor=2))]
pub fn hillslope_chemistry_to_parquet(
    sources: Vec<Source>,
    output: String,
    major: u32,
    minor: u32,
) -> PyResult<()> {
    let mut slots = 1;
    for (id, path, ..) in &sources {
        let file = File::open(path)
            .map_err(|e| PyValueError::new_err(format!("hillslope {id} {path} record 1: {e}")))?;
        slots = slots.max(
            header(&mut BufReader::new(file))
                .map_err(|e| PyValueError::new_err(format!("hillslope {id} {path} {e}")))?,
        );
    }
    let layout = Layout::new(slots, &VersionInfo::new(major, minor));
    let mut writer =
        ParquetSink::for_sources(Path::new(&output), layout.schema.clone(), sources.len())
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
    for src in &sources {
        convert(src, &layout, &mut writer)
            .map_err(|e| PyValueError::new_err(format!("hillslope {} {} {e}", src.0, src.1)))?;
    }
    writer
        .finish()
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(())
}
