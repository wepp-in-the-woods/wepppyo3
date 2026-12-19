//! Native HBP composition for mode-2 watershed routing.
use super::*;
use crate::hill_pass_combine::{CombinedRow, WeightedPassHeader};
use flate2::{write::ZlibEncoder, Compression};
use std::{fs, io::Write};

pub(super) struct RoutingMetadata {
    pub producer_offset: usize,
    pub created_offset: usize,
    pub identity_offset: usize,
    pub climate_offset: usize,
    pub climate_end: usize,
    pub climate_token: String,
    pub area: f64,
    pub particles: Vec<f64>,
    pub phosphorus: Option<[f64; 4]>,
    pub hillslope_id: u32,
    pub compatibility: Vec<u8>,
    pub calendar: String,
    pub registry: Vec<u8>,
}

pub(crate) struct RoutingShard {
    data: Vec<u8>,
    layout: Layout,
}

type Result<T> = std::result::Result<T, InterchangeError>;

const WEIGHTED_INPUT_ERROR: &str =
    "AgFields weighted routing requires daily or source-component HBP inputs";

impl RoutingShard {
    pub fn read(path: &Path) -> Result<Self> {
        let data = fs::read(path).map_err(|e| InterchangeError::io(path, e))?;
        let layout = parse_layout(&data, path)?;
        // A dry interval shard has no EVENT to trigger the hourly guard
        // in decode. The weighted writer cannot preserve intervals or a pollutant panel.
        if layout.schema_minor >= INTERVAL_MINOR {
            return Err(parse_error(path, WEIGHTED_INPUT_ERROR));
        }
        if !layout.metadata.area.is_finite() || layout.metadata.area <= 0.0 {
            return Err(parse_error(path, "Invalid HBP modeled area"));
        }
        Ok(Self { data, layout })
    }

    pub fn header(&self) -> (String, f64) {
        (
            self.layout.metadata.climate_token.clone(),
            self.layout.metadata.area,
        )
    }

    pub fn check_compatible(&self, other: &Self, path: &Path) -> Result<()> {
        let (a, b) = (&self.layout, &other.layout);
        if a.schema_major != b.schema_major
            || a.metadata.registry != b.metadata.registry
            || a.metadata.calendar != b.metadata.calendar
            || a.metadata.compatibility != b.metadata.compatibility
        {
            return Err(parse_error(
                path,
                "Incompatible HBP source schema, registry or calendar",
            ));
        }
        Ok(())
    }

    pub fn decode(&self, path: &Path) -> Result<(WeightedPassHeader, PassColumns)> {
        let l = &self.layout;
        let m = &l.metadata;
        let header = WeightedPassHeader {
            lines: Vec::new(),
            years: l.years.len() as i32,
            start_year: l.begin_year,
            climate_token: m.climate_token.clone(),
            modeled_area_m2: m.area,
            particle_diameters_m: m
                .particles
                .as_slice()
                .try_into()
                .map_err(|_| parse_error(path, "AgFields requires five particle classes"))?,
            phosphorus_values: m
                .phosphorus
                .ok_or_else(|| parse_error(path, WEIGHTED_INPUT_ERROR))?,
        };
        let mut columns = PassColumns::new();
        let mut profile = None;
        let id = extract_wepp_id(path)?;
        for e in &l.entries {
            parse_payload_into(&self.data, e, l, path, None, &mut columns, id, &mut profile)?;
            // The weighted writer only encodes daily and SRC3 records. Never
            // discard an hourly hydrograph or treat it as a component flag.
            if profile == Some(true) {
                return Err(parse_error(path, WEIGHTED_INPUT_ERROR));
            }
        }
        Ok((header, columns))
    }

    fn payload(&self, e: &DirectoryEntry) -> &[u8] {
        match e.payload {
            EntryPayload::SchemaV1 {
                payload_offset,
                payload_length,
                ..
            } => &self.data[payload_offset..payload_offset + payload_length],
            EntryPayload::SchemaV2 {
                payload_block_id,
                raw_payload_offset,
                raw_payload_length,
                ..
            } => {
                &self.layout.raw_payload_blocks[payload_block_id]
                    [raw_payload_offset..raw_payload_offset + raw_payload_length]
            }
        }
    }

    pub fn write_weighted(
        &self,
        path: &Path,
        target: &Path,
        rows: &[CombinedRow],
        area: f64,
        climate: &str,
    ) -> Result<()> {
        let l = &self.layout;
        let m = &l.metadata;
        let output_minor = u16::from(rows.iter().any(|row| row.components.is_some()));
        let mut file = self.data[..m.producer_offset].to_vec();
        file[10..12].copy_from_slice(&output_minor.to_le_bytes());
        let parent_id = extract_wepp_id(target)?;
        for label in ["wepppyo3/agfields-routing", &format!("H{parent_id}")] {
            file.extend(size(label.len(), path)?.to_le_bytes());
            file.extend(label.as_bytes());
        }
        file.extend(&self.data[m.created_offset..m.identity_offset - 4]);
        file.extend(0u32.to_le_bytes());
        let header_size = size(file.len(), path)?;
        file[13..17].copy_from_slice(&header_size.to_le_bytes());
        let checksum = crc32c(&file);
        let crc_offset = file.len() - 4;
        file[crc_offset..].copy_from_slice(&checksum.to_le_bytes());
        file.extend((extract_wepp_id(target)? as u32).to_le_bytes());
        file.extend(&self.data[m.identity_offset + 4..m.climate_offset]);
        file.extend(size(climate.len(), path)?.to_le_bytes());
        file.extend(climate.as_bytes());
        file.extend(fixed(area, path)?);
        file.extend(&self.data[m.climate_end..l.directory_start]);

        let v2 = l.schema_major == 2;
        let n = l.entries.len();
        let mut directory = Vec::new();
        directory.extend(size(n, path)?.to_le_bytes());
        let mut table = Vec::new();
        let mut raw = Vec::new();
        let mut stored = Vec::new();
        if v2 {
            table.extend(size(l.years.len(), path)?.to_le_bytes());
        }
        let start = file.len()
            + 4
            + n * if v2 { 29 } else { 27 }
            + if v2 { 4 + 37 * l.years.len() } else { 0 };
        let mut rows = rows.iter();
        for e in &l.entries {
            let source = self.payload(e);
            let padding =
                l.gregorian_calendar && e.julian_day == 366 && !is_leap_year(e.calendar_year);
            let (kind, mut day) = if padding {
                (0, source.to_vec())
            } else {
                let row = rows
                    .next()
                    .ok_or_else(|| parse_error(path, "Missing combined HBP day"))?;
                if (i32::from(row.year), row.julian as u16) != (e.calendar_year, e.julian_day) {
                    return Err(parse_error(path, "Combined HBP date mismatch"));
                }
                encode_day(source, e, row, l.schema_minor, output_minor, path)?
            };
            day[11..13].copy_from_slice(&output_minor.to_le_bytes());
            directory.extend(&source[..10]);
            directory.push(kind);
            if v2 {
                directory.extend((e.sim_year_index - 1).to_le_bytes());
                directory.extend((e.julian_day - 1).to_le_bytes());
                directory.extend(size(raw.len(), path)?.to_le_bytes());
            } else {
                directory.extend(((start + stored.len()) as u64).to_le_bytes());
            }
            directory.extend(size(day.len(), path)?.to_le_bytes());
            directory.extend(crc32c(&day).to_le_bytes());
            if v2 {
                raw.extend(day);
                if e.julian_day == 366 {
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                    encoder
                        .write_all(&raw)
                        .map_err(|e| InterchangeError::io(path, e))?;
                    let block = encoder
                        .finish()
                        .map_err(|e| InterchangeError::io(path, e))?;
                    table.extend((e.sim_year_index - 1).to_le_bytes());
                    table.extend(e.sim_year_index.to_le_bytes());
                    table.extend(366u16.to_le_bytes());
                    table.extend(366u16.to_le_bytes());
                    table.extend(((start + stored.len()) as u64).to_le_bytes());
                    table.extend(size(block.len(), path)?.to_le_bytes());
                    table.extend(size(raw.len(), path)?.to_le_bytes());
                    table.push(PAYLOAD_CODEC_ZLIB);
                    table.extend(crc32c(&block).to_le_bytes());
                    table.extend(crc32c(&raw).to_le_bytes());
                    stored.extend(block);
                    raw.clear();
                }
            } else {
                stored.extend(day);
            }
        }
        if rows.next().is_some() {
            return Err(parse_error(path, "Unexpected extra combined HBP rows"));
        }
        file.extend(&directory);
        file.extend(&table);
        file.extend(stored);
        file.extend(crc32c(&directory).to_le_bytes());
        if v2 {
            file.extend(crc32c(&table).to_le_bytes());
        }
        let checksum = file.len();
        file.extend(0u32.to_le_bytes());
        file.extend(size(n, path)?.to_le_bytes());
        if v2 {
            file.extend(size(l.years.len(), path)?.to_le_bytes());
        }
        file.extend(FOOTER_MAGIC);
        let crc = crc32c(&file);
        file[checksum..checksum + 4].copy_from_slice(&crc.to_le_bytes());
        fs::write(path, file).map_err(|e| InterchangeError::io(path, e))
    }
}

fn size(value: usize, path: &Path) -> Result<u32> {
    value
        .try_into()
        .map_err(|_| parse_error(path, "HBP size exceeds format limit"))
}
fn fixed(value: f64, path: &Path) -> Result<[u8; 8]> {
    let scaled = (value / SCALE_I64).round();
    if !scaled.is_finite() || scaled >= i64::MAX as f64 || scaled < i64::MIN as f64 {
        return Err(parse_error(path, "HBP fixed-point value out of range"));
    }
    Ok((scaled as i64).to_le_bytes())
}

// Preserve the first source's validated snapshot envelope. Only daily routing
// quantities describe the combined parent. This product is not a restart.
fn encode_day(
    source: &[u8],
    e: &DirectoryEntry,
    r: &CombinedRow,
    source_minor: u16,
    output_minor: u16,
    path: &Path,
) -> Result<(u8, Vec<u8>)> {
    let kind = match r.event {
        "NO EVENT" => 0,
        "SUBEVENT" => 1,
        "EVENT" => 2,
        _ => return Err(parse_error(path, "Invalid combined event kind")),
    };
    let mut day = source[..15].to_vec();
    day[10] = kind;
    let mut state_start = 15
        + match e.event_kind {
            0 => 16,
            1 => 48,
            2 => 12 * 8 + 2 * (4 + 5 * 8) + 16,
            _ => return Err(parse_error(path, "Invalid HBP source event")),
        };
    if e.event_kind == 2 && source_minor == 1 {
        state_start += match source.get(state_start) {
            Some(0) => 1,
            Some(1) => 1 + 27 * 8,
            _ => return Err(parse_error(path, "Invalid HBP component envelope")),
        };
    }
    if kind == 2 {
        for x in [r.dur, r.tcs, r.oalpha] {
            day.extend(x.to_le_bytes());
        }
        for x in [r.runoff, r.runvol] {
            day.extend(fixed(x, path)?);
        }
    }
    if kind > 0 {
        for x in [r.sbrunf, r.sbrunv, r.drainq, r.drrunv] {
            day.extend(fixed(x, path)?);
        }
    }
    if kind == 2 {
        day.extend(r.peakro.to_le_bytes());
        for x in [r.tdet, r.tdep] {
            day.extend(fixed(x, path)?);
        }
        let volume = scaled_i64(i64::from_le_bytes(fixed(r.runvol, path)?));
        let concentrations = [r.sedcon_1, r.sedcon_2, r.sedcon_3, r.sedcon_4, r.sedcon_5];
        if volume == 0.0 && r.runvol > 0.0 && concentrations.iter().any(|c| *c > 0.0) {
            return Err(parse_error(
                path,
                "Positive sediment mass cannot be encoded at zero HBP runoff volume",
            ));
        }
        let adjustment = if volume > 0.0 { r.runvol / volume } else { 1.0 };
        for values in [
            concentrations.map(|c| c * adjustment),
            [r.clot, r.slot, r.saot, r.laot, r.sdot],
        ] {
            day.extend(5u32.to_le_bytes());
            for x in values {
                day.extend(x.to_le_bytes());
            }
        }
    }
    for x in [r.gwbfv, r.gwdsv] {
        day.extend(fixed(x, path)?);
    }
    if kind == 2 && output_minor == 1 {
        day.push(u8::from(r.components.is_some()));
        if let Some(values) = r.components {
            for x in values {
                day.extend(x.to_le_bytes());
            }
        }
    }
    day.extend(
        source
            .get(state_start..)
            .ok_or_else(|| parse_error(path, "Missing HBP state envelope"))?,
    );
    Ok((kind, day))
}
