use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use flate2::read::ZlibDecoder;

use crate::calendar::{
    compute_sim_day_index, determine_wateryear, is_leap_year, julian_to_calendar,
    load_cli_calendar, CalendarLookup,
};
use crate::errors::InterchangeError;
use crate::hill_pass::{extract_wepp_id, PassColumns};
use crate::schema::VersionInfo;

#[path = "hill_hbp_routing.rs"]
pub(crate) mod routing;

#[path = "hill_recharge.rs"]
pub(crate) mod recharge;

const MAGIC: &[u8; 8] = b"WFPHBP01";
const FOOTER_MAGIC: &[u8; 8] = b"ENDHBP01";
const SUPPORTED_MAJOR_V1: u16 = 1;
const SUPPORTED_MINOR_V1: u16 = 1;
const SUPPORTED_MAJOR_V2: u16 = 2;
const INTERVAL_MINOR: u16 = 2;
const POLLUTANT_MINOR: u16 = 3;
const POLLUTANT_PRODUCER: &str = "wepp-forest-rs/interval-pollutants-v1";
const SUPPORTED_MINOR_V2: u16 = POLLUTANT_MINOR;
const INTERVAL_PRODUCER: &str = "wepp-forest-rs/interval-v1";
const SCALE_I64: f64 = 1e-9;
const DIM_SCALAR: u8 = 0;
const DIM_NOFE: u8 = 1;
const DIM_NOFE_LAYERS: u8 = 2;
const PAYLOAD_CODEC_ZLIB: u8 = 1;

const REQUIRED_STATE_IDS: &[u16] = &[
    1, 2, 3, 4, 5, 6, 7, 100, 101, 102, 103, 104, 200, 201, 202, 203, 204, 205, 206, 207, 208, 209,
    210, 300, 900, 901,
];

#[derive(Clone, Copy)]
struct YearEntry {
    sim_year_index: u32,
    calendar_year: i32,
    days_in_year: u16,
    first_julian_day: u16,
    last_julian_day: u16,
    single_storm_flag: u8,
}

#[derive(Clone, Copy)]
struct DirectoryEntry {
    sim_year_index: u32,
    calendar_year: i32,
    julian_day: u16,
    event_kind: u8,
    payload: EntryPayload,
}

#[derive(Clone, Copy)]
enum EntryPayload {
    SchemaV1 {
        payload_offset: usize,
        payload_length: usize,
        payload_crc32c: u32,
    },
    SchemaV2 {
        payload_block_id: usize,
        day_in_block_index: u16,
        raw_payload_offset: usize,
        raw_payload_length: usize,
        raw_payload_crc32c: u32,
    },
}

#[derive(Clone, Copy)]
struct PayloadBlockEntry {
    sim_year_index: u32,
    stored_block_offset: usize,
    stored_block_length: usize,
    raw_block_length: usize,
    payload_codec: u8,
    stored_block_crc32c: u32,
    raw_block_crc32c: u32,
}

struct Layout {
    producer: String,
    metadata: routing::RoutingMetadata,
    gregorian_calendar: bool,
    schema_major: u16,
    schema_minor: u16,
    begin_year: i32,
    npart: usize,
    nofe: u32,
    max_layers: u32,
    years: Vec<YearEntry>,
    entries: Vec<DirectoryEntry>,
    directory_start: usize,
    directory_end: usize,
    footer_start: usize,
    payload_blocks: Vec<PayloadBlockEntry>,
    raw_payload_blocks: Vec<Vec<u8>>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    fn require(&self, count: usize) -> Result<(), &'static str> {
        if self.pos + count > self.data.len() {
            return Err("truncated payload");
        }
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, &'static str> {
        self.require(1)?;
        let value = self.data[self.pos];
        self.pos += 1;
        Ok(value)
    }

    fn u16(&mut self) -> Result<u16, &'static str> {
        self.require(2)?;
        let value = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, &'static str> {
        self.require(4)?;
        let value = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(value)
    }

    fn i32(&mut self) -> Result<i32, &'static str> {
        self.require(4)?;
        let value = i32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(value)
    }

    fn u64(&mut self) -> Result<u64, &'static str> {
        self.require(8)?;
        let value = u64::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ]);
        self.pos += 8;
        Ok(value)
    }

    fn i64(&mut self) -> Result<i64, &'static str> {
        self.require(8)?;
        let value = i64::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ]);
        self.pos += 8;
        Ok(value)
    }

    fn f64(&mut self) -> Result<f64, &'static str> {
        self.require(8)?;
        let value = f64::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ]);
        self.pos += 8;
        if !value.is_finite() {
            return Err("non-finite HBP numeric value");
        }
        Ok(value)
    }

    fn raw(&mut self, count: usize) -> Result<&'a [u8], &'static str> {
        self.require(count)?;
        let start = self.pos;
        let end = start + count;
        self.pos = end;
        Ok(&self.data[start..end])
    }

    fn string(&mut self) -> Result<String, &'static str> {
        let length = self.u32()? as usize;
        let raw = self.raw(length)?;
        std::str::from_utf8(raw)
            .map(|value| value.to_string())
            .map_err(|_| "invalid utf8 string")
    }
}

fn parse_error(path: &Path, message: impl Into<String>) -> InterchangeError {
    InterchangeError::parse(path, None, message.into(), None)
}

fn crc32c(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for value in data {
        crc ^= *value as u32;
        for _ in 0..8 {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ 0x82F63B78;
            } else {
                crc >>= 1;
            }
            crc &= 0xFFFF_FFFF;
        }
    }
    crc ^ 0xFFFF_FFFF
}

fn expected_state_schema(state_id: u16) -> Option<(u8, u8, u16, u8, u8)> {
    match state_id {
        1 => Some((1, 1, 1, 1, DIM_NOFE)),
        2 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        3 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        4 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        5 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        6 => Some((1, 2, 3, 2, DIM_NOFE_LAYERS)),
        7 => Some((1, 2, 3, 2, DIM_NOFE_LAYERS)),
        100 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        101 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        102 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        103 => Some((1, 1, 2, 1, DIM_NOFE)),
        104 => Some((1, 1, 2, 1, DIM_NOFE)),
        200 => Some((1, 1, 2, 1, DIM_NOFE)),
        201 => Some((1, 2, 4, 1, DIM_NOFE)),
        202 => Some((1, 1, 2, 1, DIM_NOFE)),
        203 => Some((1, 1, 2, 1, DIM_NOFE)),
        204 => Some((1, 1, 2, 1, DIM_NOFE)),
        205 => Some((1, 1, 2, 1, DIM_NOFE)),
        206 => Some((1, 1, 2, 1, DIM_NOFE)),
        207 => Some((1, 1, 2, 1, DIM_NOFE)),
        208 => Some((1, 1, 2, 1, DIM_NOFE)),
        209 => Some((1, 1, 2, 1, DIM_NOFE)),
        210 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        300 => Some((1, 1, 5, 0, DIM_SCALAR)),
        900 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        901 => Some((1, 1, 2, 2, DIM_NOFE_LAYERS)),
        _ => None,
    }
}

fn expected_dims(kind: u8, layout: &Layout) -> Result<Vec<u32>, String> {
    match kind {
        DIM_SCALAR => Ok(vec![]),
        DIM_NOFE => Ok(vec![layout.nofe]),
        DIM_NOFE_LAYERS => Ok(vec![layout.nofe, layout.max_layers]),
        _ => Err("unknown registry dimension kind".to_string()),
    }
}

fn key_in_year_table(entry: &DirectoryEntry, years: &[YearEntry]) -> bool {
    years.iter().any(|year| {
        entry.sim_year_index == year.sim_year_index
            && entry.calendar_year == year.calendar_year
            && entry.julian_day >= year.first_julian_day
            && entry.julian_day <= year.last_julian_day
    })
}

fn validate_year_table(
    path: &Path,
    years: &[YearEntry],
    nyear: u32,
    schema_major: u16,
    simulation_mode: u8,
) -> Result<u32, InterchangeError> {
    if years.len() != nyear as usize {
        return Err(parse_error(path, "year table count mismatch"));
    }

    if matches!(schema_major, SUPPORTED_MAJOR_V2 | 3) && simulation_mode != 1 {
        return Err(parse_error(path, "schema 2.0 requires simulation_mode = 1"));
    }

    let mut expected_record_count = 0u32;
    for (index, year) in years.iter().enumerate() {
        if year.sim_year_index != (index + 1) as u32 {
            return Err(parse_error(
                path,
                "year table sim_year_index must be one-based and ordered",
            ));
        }
        if year.days_in_year < 1 {
            return Err(parse_error(
                path,
                "year table days_in_year must be positive",
            ));
        }
        if year.first_julian_day < 1 || year.last_julian_day < year.first_julian_day {
            return Err(parse_error(path, "year table julian-day range is invalid"));
        }
        if year.days_in_year != (year.last_julian_day - year.first_julian_day + 1) {
            return Err(parse_error(
                path,
                "year table days_in_year must match julian-day range",
            ));
        }
        if matches!(schema_major, SUPPORTED_MAJOR_V2 | 3) {
            if year.days_in_year != 366 {
                return Err(parse_error(
                    path,
                    "schema 2.0 year table days_in_year must be 366",
                ));
            }
            if year.first_julian_day != 1 || year.last_julian_day != 366 {
                return Err(parse_error(
                    path,
                    "schema 2.0 year table range must be 1..366",
                ));
            }
            if year.single_storm_flag != 0 {
                return Err(parse_error(path, "schema 2.0 single_storm_flag must be 0"));
            }
        }
        expected_record_count += year.days_in_year as u32;
    }

    Ok(expected_record_count)
}

fn decode_zlib_block(
    path: &Path,
    source: &[u8],
    expected_raw_length: usize,
) -> Result<Vec<u8>, InterchangeError> {
    let mut decoder = ZlibDecoder::new(source);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .map_err(|_| parse_error(path, "schema 2.x zlib decode failed"))?;
    if raw.len() != expected_raw_length {
        return Err(parse_error(path, "schema 2.x zlib decoded length mismatch"));
    }
    Ok(raw)
}

fn u64_to_usize(path: &Path, value: u64, field_name: &str) -> Result<usize, InterchangeError> {
    usize::try_from(value)
        .map_err(|_| parse_error(path, format!("{field_name} exceeds platform limits")))
}

// Reporting consumes no chemistry. Validate in place and retain only the last
// ID, so a count from the file never determines the size of an allocation.
fn read_panel(cursor: &mut Cursor<'_>) -> Result<(), &'static str> {
    let count = cursor.u32()? as usize;
    if count == 0 || count > (cursor.data.len() - cursor.pos) / (2 * 4 + 4 * 8) {
        return Err("empty or truncated pollutant panel");
    }
    let mut previous = String::new();
    for _ in 0..count {
        let id = cursor.string()?;
        let name = cursor.string()?;
        if id.trim().is_empty() || name.trim().is_empty() || id <= previous {
            return Err("expected nonblank pollutant names and strictly increasing IDs");
        }
        previous = id;
        for _ in 0..4 {
            let value = cursor.f64()?;
            if value < 0. {
                return Err("invalid pollutant coefficient");
            }
        }
    }
    Ok(())
}

fn parse_layout(data: &[u8], path: &Path) -> Result<Layout, InterchangeError> {
    parse_profile(data, path, false)
}
fn parse_profile(data: &[u8], path: &Path, recharge: bool) -> Result<Layout, InterchangeError> {
    let mut cursor = Cursor::new(data, 0);

    let magic = cursor.raw(8).map_err(|msg| parse_error(path, msg))?;
    if magic != MAGIC {
        return Err(parse_error(path, "bad magic"));
    }

    let schema_major = cursor.u16().map_err(|msg| parse_error(path, msg))?;
    let schema_minor = cursor.u16().map_err(|msg| parse_error(path, msg))?;
    if recharge && (schema_major, schema_minor) != (3, 0) {
        return Err(parse_error(
            path,
            format!("expected HBP 3.0, got {schema_major}.{schema_minor}. Regenerate every hill"),
        ));
    }
    match schema_major {
        3 if recharge => {}
        SUPPORTED_MAJOR_V1 => {
            if schema_minor > SUPPORTED_MINOR_V1 {
                return Err(parse_error(path, "unsupported schema minor"));
            }
        }
        SUPPORTED_MAJOR_V2 => {
            if schema_minor > SUPPORTED_MINOR_V2 {
                return Err(parse_error(path, "unsupported schema minor"));
            }
        }
        _ => return Err(parse_error(path, "unsupported schema major")),
    }

    let endianness = cursor.u8().map_err(|msg| parse_error(path, msg))?;
    if endianness != 1 {
        return Err(parse_error(path, "unsupported endianness"));
    }

    let header_bytes = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
    if header_bytes > data.len() {
        return Err(parse_error(path, "header length exceeds file length"));
    }

    let _compatibility_id = cursor.raw(32).map_err(|msg| parse_error(path, msg))?;
    let artifact_role = cursor.u8().map_err(|msg| parse_error(path, msg))?;
    if artifact_role != 1 {
        return Err(parse_error(path, "unsupported artifact role"));
    }
    let producer_offset = cursor.pos;
    let producer = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let _run_id = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let created_offset = cursor.pos;
    let _created_utc = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let _unit_policy_id = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let _state_registry_id = cursor.raw(32).map_err(|msg| parse_error(path, msg))?;

    let header_crc_pos = cursor.pos;
    let header_crc = cursor.u32().map_err(|msg| parse_error(path, msg))?;
    if cursor.pos != header_bytes {
        return Err(parse_error(path, "header length mismatch"));
    }

    let mut header_region = data[..header_bytes].to_vec();
    header_region[header_crc_pos..header_crc_pos + 4].fill(0);
    if crc32c(&header_region) != header_crc {
        return Err(parse_error(path, "header crc mismatch"));
    }

    if (producer == recharge::PRODUCER) != recharge
        || (recharge
            && (_state_registry_id != recharge::REGISTRY_HASH
                || _compatibility_id != recharge::SCHEMA_HASH
                || _unit_policy_id != recharge::ENCODING))
    {
        return Err(parse_error(path,format!("HBP {schema_major}.{schema_minor} incompatible recharge profile {producer} or digests")));
    }
    if producer == "wepp-forest-rs/pollutants-v1" {
        return Err(parse_error(
            path,
            "obsolete pollutant prototype, regenerate from the hillslope deck",
        ));
    }
    if (schema_minor == POLLUTANT_MINOR) != (producer == POLLUTANT_PRODUCER) {
        return Err(parse_error(
            path,
            "HBP 2.3 and pollutant interval producer must occur together",
        ));
    }
    if (schema_minor == INTERVAL_MINOR) != (producer == INTERVAL_PRODUCER) {
        return Err(parse_error(
            path,
            "HBP 2.2 and interval producer must occur together",
        ));
    }

    let identity_offset = cursor.pos;
    let hillslope_id = cursor.u32().map_err(|msg| parse_error(path, msg))?;
    let nyear = cursor.u32().map_err(|msg| parse_error(path, msg))?;
    let begin_year = cursor.i32().map_err(|msg| parse_error(path, msg))?;
    let npart = cursor.u16().map_err(|msg| parse_error(path, msg))? as usize;
    if schema_minor >= INTERVAL_MINOR && npart != CLASSES {
        return Err(parse_error(path, "interval HBP requires five classes"));
    }
    let nofe = cursor.u16().map_err(|msg| parse_error(path, msg))? as u32;
    let max_layers = cursor.u16().map_err(|msg| parse_error(path, msg))? as u32;
    let calendar_policy_id = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let gregorian_calendar = calendar_policy_id == hbp_physical_day_calendar();
    let _event_enum_version = cursor.u16().map_err(|msg| parse_error(path, msg))?;
    let simulation_mode = cursor.u8().map_err(|msg| parse_error(path, msg))?;

    if recharge
        && (!gregorian_calendar
            || hillslope_id == 0
            || nyear == 0
            || npart != 5
            || nofe == 0
            || max_layers != 10
            || _event_enum_version != 1
            || simulation_mode != 1)
    {
        return Err(parse_error(path, "invalid HBP 3.0 dimensions or calendar"));
    }
    let climate_offset = cursor.pos;
    let climate_token = cursor.string().map_err(|msg| parse_error(path, msg))?;
    let area = cursor.i64().map_err(|msg| parse_error(path, msg))?;
    let particle_count = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
    let mut particles = Vec::new();
    for _ in 0..particle_count {
        particles.push(cursor.f64().map_err(|msg| parse_error(path, msg))?);
    }
    if particle_count != npart {
        return Err(parse_error(path, "event sediment count mismatch"));
    }
    let phosphorus = if schema_minor == POLLUTANT_MINOR {
        if !gregorian_calendar {
            return Err(parse_error(path, "HBP 2.3 requires wepp-gregorian-v1"));
        }
        read_panel(&mut cursor).map_err(|msg| parse_error(path, msg))?;
        None
    } else {
        let mut values = [0.; 4];
        for value in &mut values {
            *value = cursor.f64().map_err(|msg| parse_error(path, msg))?;
        }
        Some(values)
    };

    if recharge
        && (area <= 0
            || particles.iter().any(|&x| x <= 0.)
            || phosphorus.unwrap().iter().any(|x| x.to_bits() != 0))
    {
        return Err(parse_error(path, "invalid HBP 3.0 metadata"));
    }
    let metadata = routing::RoutingMetadata {
        producer_offset,
        created_offset,
        identity_offset,
        climate_offset,
        climate_end: climate_offset + 4 + climate_token.len() + 8,
        climate_token,
        area: scaled_i64(area),
        particles,
        phosphorus,
        hillslope_id,
        compatibility: _compatibility_id.to_vec(),
        calendar: calendar_policy_id,
        registry: _state_registry_id.to_vec(),
    };
    let year_count = cursor.u32().map_err(|msg| parse_error(path, msg))?;
    let mut years = Vec::with_capacity((year_count as usize).min(data.len() / 15));
    for _ in 0..year_count {
        let entry = YearEntry {
            sim_year_index: cursor.u32().map_err(|msg| parse_error(path, msg))?,
            calendar_year: cursor.i32().map_err(|msg| parse_error(path, msg))?,
            days_in_year: cursor.u16().map_err(|msg| parse_error(path, msg))?,
            first_julian_day: cursor.u16().map_err(|msg| parse_error(path, msg))?,
            last_julian_day: cursor.u16().map_err(|msg| parse_error(path, msg))?,
            single_storm_flag: cursor.u8().map_err(|msg| parse_error(path, msg))?,
        };
        years.push(entry);
    }

    let expected_record_count =
        validate_year_table(path, &years, nyear, schema_major, simulation_mode)?;

    if recharge {
        if years.iter().enumerate().any(|(i, y)| {
            !(1..=9999).contains(&y.calendar_year)
                || begin_year.checked_add(i as i32) != Some(y.calendar_year)
        }) {
            return Err(parse_error(path, "invalid recharge history"));
        }
        if cursor
            .raw(recharge::REGISTRY.len())
            .map_err(|e| parse_error(path, e))?
            != recharge::REGISTRY
        {
            return Err(parse_error(path, "expected HBP 3.0 registry"));
        }
    } else {
        let registry_count = cursor.u32().map_err(|msg| parse_error(path, msg))?;
        let mut registry_state_ids = Vec::with_capacity(registry_count as usize);
        let mut registry_seen: HashSet<u16> = HashSet::new();

        for _ in 0..registry_count {
            let state_id = cursor.u16().map_err(|msg| parse_error(path, msg))?;
            let required_flag = cursor.u8().map_err(|msg| parse_error(path, msg))?;
            let representation_class = cursor.u8().map_err(|msg| parse_error(path, msg))?;
            let unit_class = cursor.u16().map_err(|msg| parse_error(path, msg))?;
            let rank = cursor.u8().map_err(|msg| parse_error(path, msg))?;
            let dims_kind = cursor.u8().map_err(|msg| parse_error(path, msg))?;
            let _name = cursor.string().map_err(|msg| parse_error(path, msg))?;

            if !registry_seen.insert(state_id) {
                return Err(parse_error(path, "duplicate registry state id"));
            }
            registry_state_ids.push(state_id);

            if let Some(expected) = expected_state_schema(state_id) {
                if expected
                    != (
                        required_flag,
                        representation_class,
                        unit_class,
                        rank,
                        dims_kind,
                    )
                {
                    return Err(parse_error(
                        path,
                        "state registry block does not match PS-03 schema",
                    ));
                }
            }
        }

        let registry_set: HashSet<u16> = registry_state_ids.into_iter().collect();
        if let Some(missing) = REQUIRED_STATE_IDS
            .iter()
            .find(|state_id| !registry_set.contains(state_id))
        {
            return Err(parse_error(
                path,
                format!("registry required state id missing: {missing}"),
            ));
        }
    }
    let directory_start = cursor.pos;
    let record_count = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
    if record_count != expected_record_count as usize || record_count > data.len() / 27 {
        return Err(parse_error(
            path,
            "directory record count must equal sum of year-table days",
        ));
    }
    let mut entries = Vec::with_capacity(record_count);

    for _ in 0..record_count {
        let sim_year_index = cursor.u32().map_err(|msg| parse_error(path, msg))?;
        let calendar_year = cursor.i32().map_err(|msg| parse_error(path, msg))?;
        let julian_day = cursor.u16().map_err(|msg| parse_error(path, msg))?;
        let event_kind = cursor.u8().map_err(|msg| parse_error(path, msg))?;
        let payload = match schema_major {
            SUPPORTED_MAJOR_V1 => {
                let payload_offset = u64_to_usize(
                    path,
                    cursor.u64().map_err(|msg| parse_error(path, msg))?,
                    "payload_offset_bytes",
                )?;
                let payload_length = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                if payload_length < 1 {
                    return Err(parse_error(path, "payload length must be positive"));
                }
                let payload_crc32c = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                EntryPayload::SchemaV1 {
                    payload_offset,
                    payload_length,
                    payload_crc32c,
                }
            }
            SUPPORTED_MAJOR_V2 | 3 => {
                let payload_block_id = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                let day_in_block_index = cursor.u16().map_err(|msg| parse_error(path, msg))?;
                let raw_payload_offset =
                    cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                let raw_payload_length =
                    cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                let raw_payload_crc32c = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                EntryPayload::SchemaV2 {
                    payload_block_id,
                    day_in_block_index,
                    raw_payload_offset,
                    raw_payload_length,
                    raw_payload_crc32c,
                }
            }
            _ => return Err(parse_error(path, "unsupported schema major")),
        };

        entries.push(DirectoryEntry {
            sim_year_index,
            calendar_year,
            julian_day,
            event_kind,
            payload,
        });
    }

    let directory_end = cursor.pos;
    if entries.is_empty() {
        return Err(parse_error(path, "empty day directory"));
    }
    if record_count != expected_record_count as usize {
        return Err(parse_error(
            path,
            "directory record count must equal sum of year-table days",
        ));
    }

    let mut previous_key: Option<(u32, u16)> = None;
    for entry in &entries {
        let key = (entry.sim_year_index, entry.julian_day);
        if !key_in_year_table(entry, &years) {
            return Err(parse_error(path, "directory key is outside the year table"));
        }
        if let Some(previous) = previous_key {
            if key <= previous {
                return Err(parse_error(
                    path,
                    "directory keys must be deterministic and strictly ordered",
                ));
            }
        }
        previous_key = Some(key);
    }

    match schema_major {
        SUPPORTED_MAJOR_V1 => {
            let mut expected_payload_offset = directory_end;
            for entry in &entries {
                let EntryPayload::SchemaV1 {
                    payload_offset,
                    payload_length,
                    ..
                } = entry.payload
                else {
                    return Err(parse_error(path, "unsupported schema major"));
                };
                if payload_offset != expected_payload_offset {
                    return Err(parse_error(path, "payload offsets are not deterministic"));
                }
                expected_payload_offset = expected_payload_offset
                    .checked_add(payload_length)
                    .ok_or_else(|| parse_error(path, "truncated payload"))?;
            }

            let footer_start = expected_payload_offset;
            let footer_end = footer_start.checked_add(20);
            if footer_end.is_none() || footer_end.unwrap_or(usize::MAX) > data.len() {
                return Err(parse_error(path, "truncated payload"));
            }

            let mut footer_cursor = Cursor::new(data, footer_start);
            let directory_crc = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let file_crc_pos = footer_cursor.pos;
            let file_crc = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let footer_record_count = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let footer_magic = footer_cursor.raw(8).map_err(|msg| parse_error(path, msg))?;

            if crc32c(&data[directory_start..directory_end]) != directory_crc {
                return Err(parse_error(path, "directory crc mismatch"));
            }

            let mut file_region = data.to_vec();
            file_region[file_crc_pos..file_crc_pos + 4].fill(0);
            if crc32c(&file_region) != file_crc {
                return Err(parse_error(path, "file crc mismatch"));
            }

            if footer_record_count != expected_record_count {
                return Err(parse_error(
                    path,
                    "footer record count must equal sum of year-table days",
                ));
            }

            if footer_magic != FOOTER_MAGIC {
                return Err(parse_error(path, "bad footer magic"));
            }

            Ok(Layout {
                metadata,
                gregorian_calendar,
                schema_major,
                schema_minor,
                producer,
                begin_year,
                npart,
                nofe,
                max_layers,
                years,
                entries,
                directory_start,
                directory_end,
                footer_start,
                payload_blocks: Vec::new(),
                raw_payload_blocks: Vec::new(),
            })
        }
        SUPPORTED_MAJOR_V2 | 3 => {
            let payload_block_table_start = cursor.pos;
            let payload_block_count = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
            if payload_block_count != nyear as usize {
                return Err(parse_error(
                    path,
                    "schema 2.x block count must equal year table count",
                ));
            }

            let mut payload_blocks = Vec::with_capacity(payload_block_count);
            for block_index in 0..payload_block_count {
                let payload_block_id = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                if payload_block_id != block_index as u32 {
                    return Err(parse_error(
                        path,
                        "schema 2.x payload_block_id must be contiguous and ordered",
                    ));
                }
                let block_sim_year_index = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                if block_sim_year_index != (block_index + 1) as u32 {
                    return Err(parse_error(
                        path,
                        "schema 2.x payload block sim_year_index mismatch",
                    ));
                }
                let block_day_slot_count = cursor.u16().map_err(|msg| parse_error(path, msg))?;
                let represented_day_count = cursor.u16().map_err(|msg| parse_error(path, msg))?;
                if block_day_slot_count != 366 || represented_day_count != 366 {
                    return Err(parse_error(
                        path,
                        "schema 2.0 payload block day counts must be 366",
                    ));
                }
                let stored_block_offset = u64_to_usize(
                    path,
                    cursor.u64().map_err(|msg| parse_error(path, msg))?,
                    "stored_block_offset_bytes",
                )?;
                let stored_block_length =
                    cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                let raw_block_length = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
                let payload_codec = cursor.u8().map_err(|msg| parse_error(path, msg))?;
                if payload_codec != PAYLOAD_CODEC_ZLIB {
                    return Err(parse_error(path, "schema 2.x payload codec is unsupported"));
                }
                let stored_block_crc32c = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                let raw_block_crc32c = cursor.u32().map_err(|msg| parse_error(path, msg))?;
                if stored_block_length < 1 || raw_block_length < 1 {
                    return Err(parse_error(
                        path,
                        "schema 2.x payload block lengths must be positive",
                    ));
                }
                payload_blocks.push(PayloadBlockEntry {
                    sim_year_index: block_sim_year_index,
                    stored_block_offset,
                    stored_block_length,
                    raw_block_length,
                    payload_codec,
                    stored_block_crc32c,
                    raw_block_crc32c,
                });
            }
            let payload_block_table_end = cursor.pos;

            if data.len() < 28 || payload_block_table_end > data.len() - 28 {
                return Err(parse_error(path, "truncated payload"));
            }
            let footer_start = data.len() - 28;
            let mut footer_cursor = Cursor::new(data, footer_start);
            let directory_crc = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let payload_block_table_crc =
                footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let file_crc_pos = footer_cursor.pos;
            let file_crc = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let footer_record_count = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let footer_block_count = footer_cursor.u32().map_err(|msg| parse_error(path, msg))?;
            let footer_magic = footer_cursor.raw(8).map_err(|msg| parse_error(path, msg))?;

            if footer_magic != FOOTER_MAGIC {
                return Err(parse_error(path, "bad footer magic"));
            }
            if footer_record_count != expected_record_count {
                return Err(parse_error(
                    path,
                    "footer record count must equal sum of year-table days",
                ));
            }
            if footer_record_count != 366 * nyear {
                return Err(parse_error(
                    path,
                    "schema 2.0 record count must equal 366 * nyear",
                ));
            }
            if footer_block_count != payload_block_count as u32 {
                return Err(parse_error(path, "schema 2.x footer block count mismatch"));
            }
            if footer_block_count != nyear {
                return Err(parse_error(path, "schema 2.0 block count must equal nyear"));
            }
            if crc32c(&data[directory_start..directory_end]) != directory_crc {
                return Err(parse_error(path, "directory crc mismatch"));
            }
            if crc32c(&data[payload_block_table_start..payload_block_table_end])
                != payload_block_table_crc
            {
                return Err(parse_error(path, "payload block table crc mismatch"));
            }
            let mut file_region = data.to_vec();
            file_region[file_crc_pos..file_crc_pos + 4].fill(0);
            if crc32c(&file_region) != file_crc {
                return Err(parse_error(path, "file crc mismatch"));
            }

            let mut next = payload_block_table_end;
            let mut raw_payload_blocks = Vec::with_capacity(payload_blocks.len());
            for block in &payload_blocks {
                if block.payload_codec != PAYLOAD_CODEC_ZLIB {
                    return Err(parse_error(path, "schema 2.x payload codec is unsupported"));
                }
                let stored_end = block
                    .stored_block_offset
                    .checked_add(block.stored_block_length)
                    .ok_or_else(|| parse_error(path, "truncated payload"))?;
                if stored_end > footer_start {
                    return Err(parse_error(path, "truncated payload"));
                }
                if recharge {
                    if block.stored_block_offset != next {
                        return Err(parse_error(path, "gap or overlap between recharge blocks"));
                    }
                    next = stored_end;
                    // The recharge reader validates/decompresses one year at a time.
                    continue;
                }
                let stored_block = &data[block.stored_block_offset..stored_end];
                if crc32c(stored_block) != block.stored_block_crc32c {
                    return Err(parse_error(path, "payload block stored crc mismatch"));
                }
                let raw_block = decode_zlib_block(path, stored_block, block.raw_block_length)?;
                if crc32c(&raw_block) != block.raw_block_crc32c {
                    return Err(parse_error(path, "payload block raw crc mismatch"));
                }
                raw_payload_blocks.push(raw_block);
            }

            if recharge && next != footer_start {
                return Err(parse_error(path, "trailing recharge bytes"));
            }
            let mut block_prev_day_index = vec![-1i32; payload_blocks.len()];
            let mut block_prev_raw_end = vec![0usize; payload_blocks.len()];
            let mut block_seen_count = vec![0usize; payload_blocks.len()];
            for entry in &entries {
                let EntryPayload::SchemaV2 {
                    payload_block_id,
                    day_in_block_index,
                    raw_payload_offset,
                    raw_payload_length,
                    ..
                } = entry.payload
                else {
                    return Err(parse_error(path, "unsupported schema major"));
                };
                if payload_block_id >= payload_blocks.len() {
                    return Err(parse_error(
                        path,
                        "schema 2.x directory block id is out of range",
                    ));
                }
                let block = payload_blocks[payload_block_id];
                if block.sim_year_index != entry.sim_year_index {
                    return Err(parse_error(
                        path,
                        "schema 2.x block sim_year_index must match directory key",
                    ));
                }
                if day_in_block_index > 365 {
                    return Err(parse_error(
                        path,
                        "schema 2.x day_in_block_index is out of range",
                    ));
                }
                if entry.julian_day == 0 || day_in_block_index != entry.julian_day - 1 {
                    return Err(parse_error(
                        path,
                        "schema 2.0 day_in_block_index must equal julian_day - 1",
                    ));
                }
                if raw_payload_length < 1 {
                    return Err(parse_error(path, "schema 2.x raw payload slice is invalid"));
                }
                let raw_payload_end = raw_payload_offset
                    .checked_add(raw_payload_length)
                    .ok_or_else(|| {
                        parse_error(path, "schema 2.x day slice exceeds raw block bounds")
                    })?;
                if raw_payload_end > block.raw_block_length {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slice exceeds raw block bounds",
                    ));
                }
                if day_in_block_index as i32 != block_prev_day_index[payload_block_id] + 1 {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slots must be contiguous in each block",
                    ));
                }
                if raw_payload_offset < block_prev_raw_end[payload_block_id] {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slices overlap in raw block",
                    ));
                }
                if raw_payload_offset > block_prev_raw_end[payload_block_id] {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slices must cover raw block without gaps",
                    ));
                }
                block_prev_raw_end[payload_block_id] = raw_payload_end;
                block_prev_day_index[payload_block_id] = day_in_block_index as i32;
                block_seen_count[payload_block_id] += 1;
            }
            for block_index in 0..payload_blocks.len() {
                if block_seen_count[block_index] != 366 {
                    return Err(parse_error(
                        path,
                        "schema 2.0 payload block must represent 366 day slots",
                    ));
                }
                if block_prev_day_index[block_index] != 365 {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slots must terminate at index 365",
                    ));
                }
                if block_prev_raw_end[block_index] != payload_blocks[block_index].raw_block_length {
                    return Err(parse_error(
                        path,
                        "schema 2.x day slices must cover raw block without gaps",
                    ));
                }
            }

            Ok(Layout {
                metadata,
                gregorian_calendar,
                schema_major,
                schema_minor,
                producer,
                begin_year,
                npart,
                nofe,
                max_layers,
                years,
                entries,
                directory_start,
                directory_end,
                footer_start,
                payload_blocks,
                raw_payload_blocks,
            })
        }
        _ => Err(parse_error(path, "unsupported schema major")),
    }
}

fn scaled_i64(value: i64) -> f64 {
    value as f64 * SCALE_I64
}

#[derive(Default)]
struct HbpRow {
    event: String,
    year: i16,
    sim_day_index: i32,
    julian: i16,
    month: i8,
    day_of_month: i8,
    water_year: i16,
    dur: f64,
    tcs: f64,
    oalpha: f64,
    runoff: f64,
    runvol: f64,
    sbrunf: f64,
    sbrunv: f64,
    drainq: f64,
    drrunv: f64,
    peakro: f64,
    tdet: f64,
    tdep: f64,
    sedcon_1: f64,
    sedcon_2: f64,
    sedcon_3: f64,
    sedcon_4: f64,
    sedcon_5: f64,
    clot: f64,
    slot: f64,
    saot: f64,
    laot: f64,
    sdot: f64,
    gwbfv: f64,
    gwdsv: f64,
}

impl HbpRow {
    fn push_into(self, out: &mut PassColumns, wepp_id: i32) {
        out.wepp_id.push(wepp_id);
        out.event.push(self.event);
        out.year.push(self.year);
        out.sim_day_index.push(self.sim_day_index);
        out.julian.push(self.julian);
        out.month.push(self.month);
        out.day_of_month.push(self.day_of_month);
        out.water_year.push(self.water_year);
        out.dur.push(self.dur);
        out.tcs.push(self.tcs);
        out.oalpha.push(self.oalpha);
        out.runoff.push(self.runoff);
        out.runvol.push(self.runvol);
        out.sbrunf.push(self.sbrunf);
        out.sbrunv.push(self.sbrunv);
        out.drainq.push(self.drainq);
        out.drrunv.push(self.drrunv);
        out.peakro.push(self.peakro);
        out.tdet.push(self.tdet);
        out.tdep.push(self.tdep);
        out.sedcon_1.push(self.sedcon_1);
        out.sedcon_2.push(self.sedcon_2);
        out.sedcon_3.push(self.sedcon_3);
        out.sedcon_4.push(self.sedcon_4);
        out.sedcon_5.push(self.sedcon_5);
        out.clot.push(self.clot);
        out.slot.push(self.slot);
        out.saot.push(self.saot);
        out.laot.push(self.laot);
        out.sdot.push(self.sdot);
        out.gwbfv.push(self.gwbfv);
        out.gwdsv.push(self.gwdsv);
    }
}

// Older Rust shards used one producer string for two different minor-1
// profiles. Their registry has 12 layer matrices, 13 OFE vectors and a
// scalar. Every snapshot has 11 header bytes and 4 per dimension.
// The rest is 16 groundwater bytes plus a 1/217-byte Forest source record
// or two counted 24-element f64 arrays. Never probe arbitrary flux bytes.
fn historic_hourly(
    tail: usize,
    ofes: u64,
    layers: u64,
    states: usize,
) -> Result<bool, &'static str> {
    if states != 26 {
        return Err("unexpected historical Rust state count");
    }
    let (ofes, layers) = (u128::from(ofes), u128::from(layers));
    let snapshots = 12 * (19 + 8 * ofes * layers) + 13 * (15 + 8 * ofes) + 19;
    match (tail as u128).checked_sub(snapshots) {
        Some(408) => Ok(true),
        Some(17 | 233) => Ok(false),
        _ => Err("invalid historical Rust EVENT length"),
    }
}

const HOURS: usize = 24;
const STEPS_PER_HOUR: usize = 6; // 600 s intervals
const CLASSES: usize = 5;
const INTERVAL_VALUES: usize = HOURS * STEPS_PER_HOUR * (1 + CLASSES);

fn read_hourly(cursor: &mut Cursor<'_>) -> Result<[[f64; HOURS]; 2], &'static str> {
    let mut hours = [[0.; HOURS]; 2];
    for (i, series) in hours.iter_mut().enumerate() {
        if cursor.u32()? as usize != HOURS {
            return Err("hourly EVENT requires 24 slots");
        }
        for x in series.iter_mut() {
            *x = cursor.f64()?;
            if *x < 0. {
                return Err("invalid hourly EVENT");
            }
        }
        if i == 0 && !series.iter().any(|&v| v > 0.) {
            return Err("hourly EVENT has no water");
        }
    }
    Ok(hours)
}

// wepp-forest-rs input contract, payload_validator::validate_intervals.
// Accumulate in wire order. Regrouping by hour and class can reorder up
// to 144 * 6 binary64 additions. No absolute floor for small arrivals.
fn read_intervals(
    cursor: &mut Cursor<'_>,
    row: &HbpRow,
    concentrations: &[f64],
) -> Result<[f64; 5], &'static str> {
    let [water, mass] = read_hourly(cursor)?;
    if cursor.u32()? as usize != INTERVAL_VALUES {
        return Err("interval count mismatch");
    }
    let matches = |a: f64, b: f64| {
        a.is_finite()
            && b.is_finite()
            && (a - b).abs() <= INTERVAL_VALUES as f64 * f64::EPSILON * a.max(b)
    };
    let mut classes = [0.; CLASSES];
    for h in 0..HOURS {
        let (mut volume, mut kg) = (0., 0.);
        for _ in 0..STEPS_PER_HOUR {
            let v = cursor.f64()?;
            if v < 0. {
                return Err("negative interval water");
            }
            volume += v;
            for class in &mut classes {
                let m = cursor.f64()?;
                if m < 0. || (v == 0. && m > 0.) {
                    return Err("negative or unsupported interval sediment");
                }
                *class += m;
                kg += m;
            }
        }
        if !matches(volume, water[h]) || !matches(kg, mass[h]) {
            return Err("interval totals differ from hourly EVENT");
        }
    }

    // Concentrations use the unrounded hourly volume even when runvol
    // loses significant digits at the 1e-9 m^3 scalar resolution.
    let volume: f64 = water.iter().sum();
    for (amount, &c) in classes.iter().zip(concentrations) {
        if c < 0. || !matches(*amount, volume * c) {
            return Err("interval class mass differs from concentration");
        }
    }

    // Match wepp-forest-rs pass_store::source_weights. Allow half a
    // quantum per rounded scalar (one volume, two gross kg), binary64
    // summation and the producer's REAL peak and mass conversions.
    let kg: f64 = mass.iter().sum();
    let peak = water.into_iter().fold(0., f64::max) / 3600.;
    let gross = row.tdet + row.tdep;
    let concentration: f64 = concentrations.iter().sum();
    let real_eps = f64::from(f32::EPSILON);
    let gross_error = SCALE_I64 + (real_eps + 256. * f64::EPSILON) * gross;
    let class_error = (8. * real_eps + 32. * f64::EPSILON) * kg;
    if !volume.is_finite()
        || row.runvol <= 0.
        || (volume - row.runvol).abs() > 0.5 * SCALE_I64 + HOURS as f64 * f64::EPSILON * volume
    {
        return Err("inconsistent daily runoff volume");
    }
    if (peak - row.peakro).abs() > 32. * real_eps * peak {
        return Err("inconsistent hourly peak");
    }
    if !kg.is_finite()
        || row.tdet < 0.
        || row.tdep < 0.
        || (kg - row.tdet + row.tdep).abs() > gross_error
        || (volume * concentration - kg).abs() > class_error
    {
        return Err("inconsistent completed sediment mass");
    }
    Ok(classes)
}

fn parse_payload_into(
    data: &[u8],
    entry: &DirectoryEntry,
    layout: &Layout,
    path: &Path,
    lookup: Option<&CalendarLookup>,
    out: &mut PassColumns,
    wepp_id: i32,
    profile: &mut Option<bool>,
) -> Result<(), InterchangeError> {
    let payload = match entry.payload {
        EntryPayload::SchemaV1 {
            payload_offset,
            payload_length,
            payload_crc32c,
        } => {
            let payload_end = payload_offset
                .checked_add(payload_length)
                .ok_or_else(|| parse_error(path, "truncated payload"))?;
            if payload_end > data.len() {
                return Err(parse_error(path, "truncated payload"));
            }
            let payload = &data[payload_offset..payload_end];
            if crc32c(payload) != payload_crc32c {
                return Err(parse_error(path, "payload crc mismatch"));
            }
            payload.to_vec()
        }
        EntryPayload::SchemaV2 {
            payload_block_id,
            raw_payload_offset,
            raw_payload_length,
            raw_payload_crc32c,
            ..
        } => {
            if payload_block_id >= layout.raw_payload_blocks.len() {
                return Err(parse_error(
                    path,
                    "schema 2.x directory block id is out of range",
                ));
            }
            let raw_block = &layout.raw_payload_blocks[payload_block_id];
            let payload_end = raw_payload_offset
                .checked_add(raw_payload_length)
                .ok_or_else(|| {
                    parse_error(path, "schema 2.x day slice exceeds raw block bounds")
                })?;
            if payload_end > raw_block.len() {
                return Err(parse_error(
                    path,
                    "schema 2.x day slice exceeds raw block bounds",
                ));
            }
            let payload = &raw_block[raw_payload_offset..payload_end];
            if crc32c(payload) != raw_payload_crc32c {
                return Err(parse_error(path, "raw payload crc mismatch"));
            }
            payload.to_vec()
        }
    };

    let mut cursor = Cursor::new(&payload, 0);
    let sim_year_index = cursor.u32().map_err(|msg| parse_error(path, msg))?;
    let calendar_year = cursor.i32().map_err(|msg| parse_error(path, msg))?;
    let julian_day = cursor.u16().map_err(|msg| parse_error(path, msg))?;
    let event_kind = cursor.u8().map_err(|msg| parse_error(path, msg))?;
    let payload_schema_minor = cursor.u16().map_err(|msg| parse_error(path, msg))?;
    let state_snapshot_count = cursor.u16().map_err(|msg| parse_error(path, msg))? as usize;

    if (sim_year_index, calendar_year, julian_day, event_kind)
        != (
            entry.sim_year_index,
            entry.calendar_year,
            entry.julian_day,
            entry.event_kind,
        )
    {
        return Err(parse_error(path, "payload and directory key mismatch"));
    }

    let expected_minor = match layout.schema_minor {
        POLLUTANT_MINOR => INTERVAL_MINOR,
        minor => minor,
    };
    if payload_schema_minor != expected_minor {
        return Err(parse_error(path, "unsupported payload minor"));
    }

    let month_day = julian_to_calendar(calendar_year, julian_day as i32, lookup);
    let water_year = determine_wateryear(calendar_year, julian_day as i32);
    let sim_day_index =
        compute_sim_day_index(calendar_year, julian_day as i32, layout.begin_year, lookup);
    if sim_day_index < 1 {
        return Err(parse_error(
            path,
            format!("Computed negative simulation day index ({sim_day_index})"),
        ));
    }

    let mut row = HbpRow {
        event: match event_kind {
            0 => "NO EVENT".to_string(),
            1 => "SUBEVENT".to_string(),
            2 => "EVENT".to_string(),
            _ => return Err(parse_error(path, "unsupported event kind")),
        },
        year: calendar_year as i16,
        sim_day_index,
        julian: julian_day as i16,
        month: month_day.0 as i8,
        day_of_month: month_day.1 as i8,
        water_year: water_year as i16,
        ..Default::default()
    };

    match event_kind {
        0 => {
            row.gwbfv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.gwdsv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
        }
        1 => {
            row.sbrunf = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.sbrunv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.drainq = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.drrunv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.gwbfv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.gwdsv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
        }
        2 => {
            row.dur = cursor.f64().map_err(|msg| parse_error(path, msg))?;
            row.tcs = cursor.f64().map_err(|msg| parse_error(path, msg))?;
            row.oalpha = cursor.f64().map_err(|msg| parse_error(path, msg))?;
            row.runoff = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.runvol = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.sbrunf = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.sbrunv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.drainq = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.drrunv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.peakro = cursor.f64().map_err(|msg| parse_error(path, msg))?;
            row.tdet = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.tdep = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);

            let sediment_count = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
            if sediment_count != layout.npart {
                return Err(parse_error(path, "event sediment count mismatch"));
            }
            if sediment_count > 5 {
                return Err(parse_error(path, "unsupported sediment class count"));
            }
            let mut sed_values = Vec::with_capacity(sediment_count);
            for _ in 0..sediment_count {
                sed_values.push(cursor.f64().map_err(|msg| parse_error(path, msg))?);
            }

            let fraction_count = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
            if fraction_count != layout.npart {
                return Err(parse_error(path, "event particle fraction count mismatch"));
            }
            if fraction_count > 5 {
                return Err(parse_error(path, "unsupported particle fraction count"));
            }
            let mut fraction_values = Vec::with_capacity(fraction_count);
            for _ in 0..fraction_count {
                fraction_values.push(cursor.f64().map_err(|msg| parse_error(path, msg))?);
            }

            row.sedcon_1 = *sed_values.first().unwrap_or(&0.0);
            row.sedcon_2 = *sed_values.get(1).unwrap_or(&0.0);
            row.sedcon_3 = *sed_values.get(2).unwrap_or(&0.0);
            row.sedcon_4 = *sed_values.get(3).unwrap_or(&0.0);
            row.sedcon_5 = *sed_values.get(4).unwrap_or(&0.0);
            row.clot = *fraction_values.first().unwrap_or(&0.0);
            row.slot = *fraction_values.get(1).unwrap_or(&0.0);
            row.saot = *fraction_values.get(2).unwrap_or(&0.0);
            row.laot = *fraction_values.get(3).unwrap_or(&0.0);
            row.sdot = *fraction_values.get(4).unwrap_or(&0.0);

            if payload_schema_minor == INTERVAL_MINOR {
                if fraction_values.iter().any(|&x| x < 0.) {
                    return Err(parse_error(path, "negative particle flow fraction"));
                }
                read_intervals(&mut cursor, &row, &sed_values)
                    .map_err(|msg| parse_error(path, msg))?;
            } else if payload_schema_minor == 1
                && (layout.schema_major == 2
                    || matches!(
                        layout.producer.as_str(),
                        "openwepp-hillslope-cli"
                            | "wepp-forest/hourly-v1"
                            | "wepp-forest-rs/hourly-v1"
                    ))
            {
                let hourly = match layout.producer.as_str() {
                    "openwepp-hillslope-cli"
                    | "wepp-forest/hourly-v1"
                    | "wepp-forest-rs/hourly-v1" => true,
                    "wepp-forest-rs" => historic_hourly(
                        payload.len() - cursor.pos,
                        layout.nofe.into(),
                        layout.max_layers.into(),
                        state_snapshot_count,
                    )
                    .map_err(|msg| parse_error(path, msg))?,
                    _ => false,
                };
                if profile
                    .replace(hourly)
                    .is_some_and(|previous| previous != hourly)
                {
                    return Err(parse_error(path, "mixed EVENT layouts in one shard"));
                }
                if hourly {
                    read_hourly(&mut cursor).map_err(|msg| parse_error(path, msg))?;
                }
            }

            row.gwbfv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
            row.gwdsv = scaled_i64(cursor.i64().map_err(|msg| parse_error(path, msg))?);
        }
        _ => unreachable!(),
    }

    if payload_schema_minor == INTERVAL_MINOR
        && [
            row.dur, row.tcs, row.oalpha, row.runoff, row.sbrunf, row.sbrunv, row.drainq,
            row.drrunv, row.gwbfv, row.gwdsv,
        ]
        .iter()
        .any(|&x| x < 0.)
    {
        return Err(parse_error(path, "negative HBP 2.2 daily value"));
    }

    let components = if event_kind == 2 && payload_schema_minor == 1 && *profile != Some(true) {
        read_source_components(&mut cursor).map_err(|msg| parse_error(path, msg))?
    } else {
        None
    };

    let mut state_ids_seen: HashSet<u16> = HashSet::new();

    for _ in 0..state_snapshot_count {
        let state_id = cursor.u16().map_err(|msg| parse_error(path, msg))?;
        let entry_length = cursor.u32().map_err(|msg| parse_error(path, msg))? as usize;
        let entry_end = cursor.pos + entry_length;
        if entry_end > payload.len() {
            return Err(parse_error(path, "truncated state entry"));
        }
        if !state_ids_seen.insert(state_id) {
            return Err(parse_error(path, "duplicate state id"));
        }

        let mut state_cursor = Cursor::new(&payload, cursor.pos);
        let required_flag = state_cursor.u8().map_err(|msg| parse_error(path, msg))?;
        let representation_class = state_cursor.u8().map_err(|msg| parse_error(path, msg))?;
        let unit_class = state_cursor.u16().map_err(|msg| parse_error(path, msg))?;
        let rank = state_cursor.u8().map_err(|msg| parse_error(path, msg))? as usize;

        let mut dims = Vec::with_capacity(rank);
        for _ in 0..rank {
            dims.push(state_cursor.u32().map_err(|msg| parse_error(path, msg))?);
        }

        if let Some(expected) = expected_state_schema(state_id) {
            if required_flag != expected.0 {
                return Err(parse_error(
                    path,
                    "state required flag does not match registry",
                ));
            }
            if representation_class != expected.1 {
                return Err(parse_error(
                    path,
                    "state representation does not match registry",
                ));
            }
            if unit_class != expected.2 {
                return Err(parse_error(
                    path,
                    "state unit class does not match registry",
                ));
            }
            if rank as u8 != expected.3 {
                return Err(parse_error(path, "state rank does not match registry"));
            }
            let expected_dims =
                expected_dims(expected.4, layout).map_err(|message| parse_error(path, message))?;
            if dims != expected_dims {
                return Err(parse_error(path, "state dimensions do not match registry"));
            }
        }

        let mut value_count: usize = 1;
        for dim in &dims {
            value_count = value_count.saturating_mul(*dim as usize);
        }

        match representation_class {
            1 => {
                for _ in 0..value_count {
                    let _ = state_cursor.i64().map_err(|msg| parse_error(path, msg))?;
                }
            }
            2 => {
                for _ in 0..value_count {
                    let _ = state_cursor.f64().map_err(|msg| parse_error(path, msg))?;
                }
            }
            _ => return Err(parse_error(path, "unsupported state representation")),
        }

        if state_cursor.pos != entry_end {
            return Err(parse_error(path, "state entry length mismatch"));
        }

        if required_flag != 1 {
            return Err(parse_error(path, "required state marked optional"));
        }

        cursor.pos = entry_end;
    }

    if cursor.pos != payload.len() {
        return Err(parse_error(path, "payload has trailing bytes"));
    }

    if let Some(missing) = REQUIRED_STATE_IDS
        .iter()
        .find(|state_id| !state_ids_seen.contains(state_id))
    {
        return Err(parse_error(
            path,
            format!("required state id missing: {missing}"),
        ));
    }

    // Schema-2 non-leap day 366 is storage padding under the explicit new policy.
    // Validate the entire payload above before omitting it from dated output.
    if layout.gregorian_calendar && julian_day == 366 && !is_leap_year(calendar_year) {
        if layout.schema_major != SUPPORTED_MAJOR_V2
            || event_kind != 0
            || (payload_schema_minor == INTERVAL_MINOR && (row.gwbfv != 0. || row.gwdsv != 0.))
        {
            return Err(parse_error(path, "invalid Gregorian non-leap day 366"));
        }
        return Ok(());
    }
    out.components_v3 = layout.schema_minor == 1 && *profile != Some(true);
    out.components.push(components);
    row.push_into(out, wepp_id);
    Ok(())
}

/// Calendar used for physical-day exports of Gregorian HBP shards.
#[pyo3::pyfunction]
pub fn hbp_physical_day_calendar() -> &'static str {
    "wepp-gregorian-v1"
}

pub fn hillslope_hbp_to_columns(
    path: &Path,
    cli_calendar_path: Option<&Path>,
    _version: &VersionInfo,
) -> Result<PassColumns, InterchangeError> {
    let lookup = match cli_calendar_path {
        Some(path) => Some(load_cli_calendar(path)?),
        None => None,
    };

    let wepp_id = extract_wepp_id(path)?;

    let mut file = File::open(path).map_err(|err| InterchangeError::io(path, err))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|err| InterchangeError::io(path, err))?;

    let layout = parse_layout(&data, path)?;
    if layout.schema_minor == POLLUTANT_MINOR {
        let expected = format!("H{}.hbp", layout.metadata.hillslope_id);
        if layout.metadata.hillslope_id == 0 || path.file_name() != Some(expected.as_ref()) {
            return Err(parse_error(
                path,
                format!("HBP hillslope identity requires {expected}"),
            ));
        }
    }
    let _ = (
        layout.directory_start,
        layout.directory_end,
        layout.footer_start,
        layout.years.len(),
    );

    let mut out = PassColumns::new();
    let mut profile = None;
    for entry in &layout.entries {
        parse_payload_into(
            &data,
            entry,
            &layout,
            path,
            lookup.as_ref(),
            &mut out,
            wepp_id,
            &mut profile,
        )?;
    }

    Ok(out)
}

// Reporting retains the aggregate event columns. Consume and validate the
// native routing operands before reading the daily state snapshots.
fn read_source_components(cursor: &mut Cursor<'_>) -> Result<Option<[f64; 27]>, &'static str> {
    match cursor.u8()? {
        0 => Ok(None),
        1 => {
            let mut values = [0.0; 27];
            for x in &mut values {
                *x = cursor.f64()?;
                if !x.is_finite() || *x < 0.0 || *x > f32::MAX as f64 {
                    return Err("invalid runoff source components");
                }
            }
            if values[2] == 0.0
                || values[3..].iter().all(|&v| v == 0.0)
                || (values[0] == 0.0 && values[1] != 0.0)
            {
                return Err("invalid runoff source components");
            }
            Ok(Some(values))
        }
        _ => Err("invalid source component flag"),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        crc32c, expected_state_schema, hillslope_hbp_to_columns, read_source_components, Cursor,
        EntryPayload, REQUIRED_STATE_IDS, SUPPORTED_MAJOR_V1, SUPPORTED_MAJOR_V2,
    };
    use crate::ag_fields::Source as AgFieldsSource;
    use crate::errors::InterchangeError;
    use crate::hill_pass::{
        ag_fields_hillslope_pass_files_to_parquet, hillslope_pass_files_to_parquet,
    };
    use crate::schema::VersionInfo;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const DIR_V2_ROW_SIZE: usize = 29;
    const TABLE_V2_ENTRY_SIZE: usize = 37;

    struct Schema2Fixture {
        bytes: Vec<u8>,
        directory_start: usize,
        directory_len: usize,
        table_start: usize,
        table_len: usize,
        footer_start: usize,
    }

    fn write_temp_hbp(bytes: &[u8]) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after UNIX_EPOCH")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("wepp_interchange_hbp_tests_{nonce}"));
        fs::create_dir_all(&dir).expect("temp dir should be created");
        let path = dir.join("H1.hbp");
        fs::write(&path, bytes).expect("fixture should be written");
        path
    }

    fn assert_parse_message(err: InterchangeError, expected_fragment: &str) {
        match err {
            InterchangeError::Parse { message, .. } => {
                assert!(
                    message.contains(expected_fragment),
                    "expected parse message to contain '{expected_fragment}', got '{message}'"
                );
            }
            other => panic!("expected parse error, got {other:?}"),
        }
    }

    fn put_u8(buf: &mut Vec<u8>, value: u8) {
        buf.push(value);
    }

    fn put_u16(buf: &mut Vec<u8>, value: u16) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u32(buf: &mut Vec<u8>, value: u32) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_i32(buf: &mut Vec<u8>, value: i32) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u64(buf: &mut Vec<u8>, value: u64) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_i64(buf: &mut Vec<u8>, value: i64) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_f64(buf: &mut Vec<u8>, value: f64) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn put_string(buf: &mut Vec<u8>, value: &str) {
        put_u32(buf, value.len() as u32);
        buf.extend_from_slice(value.as_bytes());
    }

    fn put_u32_at(buf: &mut [u8], offset: usize, value: u32) {
        buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u16_at(buf: &mut [u8], offset: usize, value: u16) {
        buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn read_u32_at(buf: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes([
            buf[offset],
            buf[offset + 1],
            buf[offset + 2],
            buf[offset + 3],
        ])
    }

    fn state_dims(dims_kind: u8, nofe: u32, max_layers: u32) -> Vec<u32> {
        match dims_kind {
            0 => vec![],
            1 => vec![nofe],
            2 => vec![nofe, max_layers],
            _ => panic!("unknown dims_kind {dims_kind}"),
        }
    }

    fn build_state_entry(state_id: u16, nofe: u32, max_layers: u32) -> Vec<u8> {
        let (required_flag, representation_class, unit_class, rank, dims_kind) =
            expected_state_schema(state_id).expect("required state schema should exist");
        let dims = state_dims(dims_kind, nofe, max_layers);
        assert_eq!(dims.len(), rank as usize);

        let mut entry = Vec::new();
        put_u8(&mut entry, required_flag);
        put_u8(&mut entry, representation_class);
        put_u16(&mut entry, unit_class);
        put_u8(&mut entry, rank);
        for dim in &dims {
            put_u32(&mut entry, *dim);
        }
        let value_count = dims.iter().copied().product::<u32>().max(1) as usize;
        match representation_class {
            1 => {
                for _ in 0..value_count {
                    put_i64(&mut entry, 0);
                }
            }
            2 => {
                for _ in 0..value_count {
                    put_f64(&mut entry, 0.0);
                }
            }
            _ => panic!("unsupported representation_class {representation_class}"),
        }

        let mut out = Vec::new();
        put_u16(&mut out, state_id);
        put_u32(&mut out, entry.len() as u32);
        out.extend_from_slice(&entry);
        out
    }

    fn build_no_event_payload(
        sim_year_index: u32,
        calendar_year: i32,
        julian_day: u16,
        nofe: u32,
        max_layers: u32,
        payload_minor: u16,
    ) -> Vec<u8> {
        let mut payload = Vec::new();
        put_u32(&mut payload, sim_year_index);
        put_i32(&mut payload, calendar_year);
        put_u16(&mut payload, julian_day);
        put_u8(&mut payload, 0); // NO_EVENT
        put_u16(&mut payload, payload_minor);
        put_u16(&mut payload, REQUIRED_STATE_IDS.len() as u16);
        put_i64(&mut payload, 0); // baseflow_volume_m3
        put_i64(&mut payload, 0); // dissolved_storage_volume_m3
        for state_id in REQUIRED_STATE_IDS {
            payload.extend_from_slice(&build_state_entry(*state_id, nofe, max_layers));
        }
        payload
    }

    fn append_common_prefix(
        schema_major: u16,
        schema_minor: u16,
        nyear: u32,
        begin_year: i32,
        simulation_mode: u8,
        calendar_policy: &str,
        producer: &str,
    ) -> Vec<u8> {
        let mut file = Vec::new();

        let mut header = Vec::new();
        header.extend_from_slice(b"WFPHBP01");
        put_u16(&mut header, schema_major);
        put_u16(&mut header, schema_minor);
        put_u8(&mut header, 1); // little endian
        let header_bytes_pos = header.len();
        put_u32(&mut header, 0); // header_bytes placeholder
        header.extend_from_slice(&[0u8; 32]); // compatibility_id
        put_u8(&mut header, 1); // artifact_role hillslope_shard
        put_string(&mut header, producer);
        put_string(&mut header, "ps15");
        put_string(&mut header, "2026-05-14T00:00:00Z");
        put_string(&mut header, "metric-v1");
        header.extend_from_slice(&[0u8; 32]); // state_registry_id
        let header_crc_pos = header.len();
        put_u32(&mut header, 0); // header_crc32c placeholder
        let header_bytes = header.len() as u32;
        put_u32_at(&mut header, header_bytes_pos, header_bytes);
        let header_crc = crc32c(&header);
        put_u32_at(&mut header, header_crc_pos, header_crc);
        file.extend_from_slice(&header);

        let npart = if schema_minor == 2 { 5u16 } else { 1 };
        let nofe = 1u16;
        let max_layers = 1u16;
        put_u32(&mut file, 1); // hillslope_id
        put_u32(&mut file, nyear);
        put_i32(&mut file, begin_year);
        put_u16(&mut file, npart);
        put_u16(&mut file, nofe);
        put_u16(&mut file, max_layers);
        put_string(&mut file, calendar_policy);
        put_u16(&mut file, 1); // event_enum_version
        put_u8(&mut file, simulation_mode);

        put_string(&mut file, "p1.cli");
        // Give the interval shard a valid 1 m^2 area for routing tests.
        put_i64(&mut file, if schema_minor == 2 { 1_000_000_000 } else { 0 });
        put_u32(&mut file, npart as u32);
        for _ in 0..npart {
            put_f64(&mut file, 0.001);
        }
        put_f64(&mut file, 0.0);
        put_f64(&mut file, 0.0);
        put_f64(&mut file, 0.0);
        put_f64(&mut file, 0.0);

        put_u32(&mut file, nyear);
        for y in 0..nyear {
            put_u32(&mut file, y + 1);
            put_i32(&mut file, begin_year + y as i32);
            if schema_major == SUPPORTED_MAJOR_V2 {
                put_u16(&mut file, 366);
                put_u16(&mut file, 1);
                put_u16(&mut file, 366);
                put_u8(&mut file, 0);
            } else {
                put_u16(&mut file, 1);
                put_u16(&mut file, 1);
                put_u16(&mut file, 1);
                put_u8(&mut file, 0);
            }
        }

        put_u32(&mut file, REQUIRED_STATE_IDS.len() as u32);
        for state_id in REQUIRED_STATE_IDS {
            let (required_flag, representation_class, unit_class, rank, dims_kind) =
                expected_state_schema(*state_id).expect("required state schema should exist");
            put_u16(&mut file, *state_id);
            put_u8(&mut file, required_flag);
            put_u8(&mut file, representation_class);
            put_u16(&mut file, unit_class);
            put_u8(&mut file, rank);
            put_u8(&mut file, dims_kind);
            put_string(&mut file, &format!("state_{state_id}"));
        }

        file
    }

    fn build_schema1_fixture() -> Vec<u8> {
        let mut file = append_common_prefix(
            SUPPORTED_MAJOR_V1,
            0,
            1,
            2004,
            1,
            "gregorian",
            "ps15-wepppyo3-test",
        );
        let payload = build_no_event_payload(1, 2004, 1, 1, 1, 0);
        let payload_crc = crc32c(&payload);

        let directory_start = file.len();
        let directory_len = 4 + 27;
        let payload_offset = directory_start + directory_len;
        let mut directory = Vec::new();
        put_u32(&mut directory, 1); // record_count
        put_u32(&mut directory, 1); // sim_year_index
        put_i32(&mut directory, 2004);
        put_u16(&mut directory, 1);
        put_u8(&mut directory, 0); // NO_EVENT
        put_u64(&mut directory, payload_offset as u64);
        put_u32(&mut directory, payload.len() as u32);
        put_u32(&mut directory, payload_crc);

        file.extend_from_slice(&directory);
        file.extend_from_slice(&payload);

        let directory_crc = crc32c(&directory);
        put_u32(&mut file, directory_crc);
        let file_crc_pos = file.len();
        put_u32(&mut file, 0);
        put_u32(&mut file, 1); // record_count
        file.extend_from_slice(b"ENDHBP01");
        let file_crc = crc32c(&file);
        put_u32_at(&mut file, file_crc_pos, file_crc);
        file
    }

    fn build_schema2_fixture() -> Schema2Fixture {
        build_schema2_calendar_fixture(2004, "gregorian")
    }

    fn build_schema2_calendar_fixture(begin_year: i32, policy: &str) -> Schema2Fixture {
        dry_shard(begin_year, policy, 0, "ps15-wepppyo3-test")
    }

    fn dry_shard(begin_year: i32, policy: &str, minor: u16, producer: &str) -> Schema2Fixture {
        let mut file = append_common_prefix(
            SUPPORTED_MAJOR_V2,
            minor,
            1,
            begin_year,
            1,
            policy,
            producer,
        );

        let mut raw_offsets = Vec::with_capacity(366);
        let mut raw_lengths = Vec::with_capacity(366);
        let mut raw_payload_crcs = Vec::with_capacity(366);
        let mut raw_block = Vec::new();
        for day in 1..=366u16 {
            let payload = build_no_event_payload(1, begin_year, day, 1, 1, minor);
            raw_offsets.push(raw_block.len() as u32);
            raw_lengths.push(payload.len() as u32);
            raw_payload_crcs.push(crc32c(&payload));
            raw_block.extend_from_slice(&payload);
        }

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder
            .write_all(&raw_block)
            .expect("schema2 raw block should compress");
        let stored_block = encoder.finish().expect("zlib encoder should finish");
        let stored_crc = crc32c(&stored_block);
        let raw_block_crc = crc32c(&raw_block);

        let directory_start = file.len();
        let directory_len = 4 + 366 * DIR_V2_ROW_SIZE;
        let table_start = directory_start + directory_len;
        let table_len = 4 + TABLE_V2_ENTRY_SIZE;
        let payload_block_region_start = table_start + table_len;
        let stored_block_offset = payload_block_region_start as u64;

        let mut directory = Vec::new();
        put_u32(&mut directory, 366);
        for day in 1..=366u16 {
            let idx = (day - 1) as usize;
            put_u32(&mut directory, 1); // sim_year_index
            put_i32(&mut directory, begin_year);
            put_u16(&mut directory, day);
            put_u8(&mut directory, 0); // NO_EVENT
            put_u32(&mut directory, 0); // payload_block_id
            put_u16(&mut directory, day - 1); // day_in_block_index
            put_u32(&mut directory, raw_offsets[idx]);
            put_u32(&mut directory, raw_lengths[idx]);
            put_u32(&mut directory, raw_payload_crcs[idx]);
        }

        let mut table = Vec::new();
        put_u32(&mut table, 1); // block_count
        put_u32(&mut table, 0); // payload_block_id
        put_u32(&mut table, 1); // sim_year_index
        put_u16(&mut table, 366); // block_day_slot_count
        put_u16(&mut table, 366); // represented_day_count
        put_u64(&mut table, stored_block_offset);
        put_u32(&mut table, stored_block.len() as u32);
        put_u32(&mut table, raw_block.len() as u32);
        put_u8(&mut table, 1); // payload_codec zlib
        put_u32(&mut table, stored_crc);
        put_u32(&mut table, raw_block_crc);

        file.extend_from_slice(&directory);
        file.extend_from_slice(&table);
        file.extend_from_slice(&stored_block);
        let footer_start = file.len();

        let directory_crc = crc32c(&directory);
        let table_crc = crc32c(&table);
        put_u32(&mut file, directory_crc);
        put_u32(&mut file, table_crc);
        let file_crc_pos = file.len();
        put_u32(&mut file, 0);
        put_u32(&mut file, 366); // record_count
        put_u32(&mut file, 1); // block_count
        file.extend_from_slice(b"ENDHBP01");
        let file_crc = crc32c(&file);
        put_u32_at(&mut file, file_crc_pos, file_crc);

        Schema2Fixture {
            bytes: file,
            directory_start,
            directory_len,
            table_start,
            table_len,
            footer_start,
        }
    }

    fn schema2_row_start(fixture: &Schema2Fixture, day_slot: usize) -> usize {
        fixture.directory_start + 4 + day_slot * DIR_V2_ROW_SIZE
    }

    fn schema2_block_entry_start(fixture: &Schema2Fixture) -> usize {
        fixture.table_start + 4
    }

    fn refresh_schema2_crc_fields(fixture: &mut Schema2Fixture) {
        let directory_end = fixture.directory_start + fixture.directory_len;
        let table_end = fixture.table_start + fixture.table_len;
        let directory_crc = crc32c(&fixture.bytes[fixture.directory_start..directory_end]);
        let table_crc = crc32c(&fixture.bytes[fixture.table_start..table_end]);
        put_u32_at(&mut fixture.bytes, fixture.footer_start, directory_crc);
        put_u32_at(&mut fixture.bytes, fixture.footer_start + 4, table_crc);
        put_u32_at(&mut fixture.bytes, fixture.footer_start + 8, 0);
        let file_crc = crc32c(&fixture.bytes);
        put_u32_at(&mut fixture.bytes, fixture.footer_start + 8, file_crc);
    }

    const INTERVAL_SHARD: &[u8] = include_bytes!("../tests/fixtures/hourly-reporting/interval.hbp");

    const PANEL: &[u8] = include_bytes!("../tests/fixtures/hourly-reporting/panel.hbp");
    const DRY_PANEL: &[u8] = include_bytes!("../tests/fixtures/hourly-reporting/panel-dry.hbp");

    #[test]
    fn invalid_panel_metadata_fails_even_without_surface_events() {
        for source in [PANEL, DRY_PANEL] {
            let path = std::path::Path::new("H1.hbp");
            let offset = |s: &[u8]| source.windows(s.len()).position(|b| b == s).unwrap();
            let id = offset(b"NO3_N");
            let name = offset(b"Nitrate as N");
            let coefficient = name + b"Nitrate as N".len();
            let header = u32::from_le_bytes(source[13..17].try_into().unwrap()) as usize;
            for (index, bytes, message) in [
                (id - 8, &0u32.to_le_bytes()[..], "empty"),
                (id - 8, &u32::MAX.to_le_bytes(), "truncated"),
                (id - 4, &u32::MAX.to_le_bytes(), "truncated"),
                (id, b"     ", "nonblank"),
                (id, b"ZZZZZ", "increasing"),
                (name, &[0xff], "utf8"),
                (coefficient, &f64::NAN.to_le_bytes(), "non-finite"),
                (coefficient, &(-1f64).to_le_bytes(), "coefficient"),
                (offset(b"wepp-gregorian-v1"), b"X", "gregorian"),
                (offset(b"interval-pollutants"), b"X", "producer"),
                (10, &[2], "producer"),
            ] {
                let mut file = source.to_vec();
                file[index..index + bytes.len()].copy_from_slice(bytes);
                put_u32_at(&mut file, header - 4, 0);
                let crc = crc32c(&file[..header]);
                put_u32_at(&mut file, header - 4, crc);
                let end = file.len() - 20;
                put_u32_at(&mut file, end, 0);
                let crc = crc32c(&file);
                put_u32_at(&mut file, end, crc);
                assert_parse_message(super::parse_layout(&file, path).err().unwrap(), message);
            }
        }
    }

    #[test]
    fn duplicate_panel_ids_are_invalid() {
        let mut panel = Vec::new();
        put_u32(&mut panel, 2);
        for name in ["first", "second"] {
            put_string(&mut panel, "TP");
            put_string(&mut panel, name);
            panel.extend([0; 32]);
        }
        assert!(super::read_panel(&mut super::Cursor::new(&panel, 0))
            .unwrap_err()
            .contains("increasing"));
    }

    #[test]
    fn interval_producer_and_minor_are_paired_even_without_events() {
        for (minor, producer) in [
            (2, "wepp-forest-rs/hourly-v1"),
            (1, super::INTERVAL_PRODUCER),
            (0, super::INTERVAL_PRODUCER),
            (3, super::INTERVAL_PRODUCER),
        ] {
            let fixture = dry_shard(2021, "wepp-gregorian-v1", minor, producer);
            let path = write_temp_hbp(&fixture.bytes);
            let err = hillslope_hbp_to_columns(&path, None, &VersionInfo::new(1, 0))
                .err()
                .unwrap();
            assert_parse_message(err, "interval producer");
        }
    }

    #[test]
    fn interval_shards_report_but_cannot_be_weighted_even_when_dry() {
        use crate::hill_pass_combine::{combine_weighted_hillslope_pass_files, WeightedPassSource};
        let dry = dry_shard(2020, "wepp-gregorian-v1", 2, super::INTERVAL_PRODUCER);
        for (bytes, days) in [(dry.bytes.as_slice(), 366), (INTERVAL_SHARD, 365)] {
            let path = write_temp_hbp(bytes);
            let out = hillslope_hbp_to_columns(&path, None, &VersionInfo::new(1, 0)).unwrap();
            assert_eq!(out.len(), days);
            assert!(!out.components_v3 && out.components.iter().all(Option::is_none));
            if days == 366 {
                assert!(out.event.iter().all(|e| e == "NO EVENT"));
                assert_eq!((out.year[365], out.julian[365]), (2020, 366));
            } else {
                assert_eq!(out.event[0], "SUBEVENT");
                assert_eq!(out.event[58], "EVENT");
                assert_eq!(out.gwbfv[58], 20.772708893);
                assert_eq!(out.gwdsv[58], 10.386354446);
            }
            let target = path.with_file_name("H2.hbp");
            let source = WeightedPassSource {
                source_id: "test".into(),
                path,
                represented_area_m2: 1.,
            };
            let err = combine_weighted_hillslope_pass_files(
                &[source],
                &target,
                1.,
                "p2.cli",
                "ag_fields_v1",
            )
            .err()
            .unwrap();
            assert_parse_message(err, "daily or source-component HBP inputs");
            assert!(!target.exists());
        }
    }

    // Exercise the payload reader on a single decompressed day. Recompute
    // its CRC so that invalid fields reach the relevant semantic guard.
    fn reject_day(day: usize, change: impl Fn(&mut Vec<u8>), expected: &str) {
        for source in [INTERVAL_SHARD, PANEL] {
            let path = std::path::Path::new("H1.hbp");
            let mut layout = super::parse_layout(source, path).unwrap();
            let mut entry = layout.entries[day - 1];
            let EntryPayload::SchemaV2 {
                raw_payload_offset: offset,
                ref mut raw_payload_length,
                ref mut raw_payload_crc32c,
                ..
            } = entry.payload
            else {
                unreachable!()
            };
            let mut payload =
                layout.raw_payload_blocks[0][offset..offset + *raw_payload_length].to_vec();
            change(&mut payload);
            *raw_payload_length = payload.len();
            *raw_payload_crc32c = crc32c(&payload);
            let block = &mut layout.raw_payload_blocks[0];
            block.truncate(offset);
            block.extend(payload);
            let err = super::parse_payload_into(
                source,
                &entry,
                &layout,
                path,
                None,
                &mut super::PassColumns::new(),
                1,
                &mut None,
            )
            .unwrap_err();
            assert_parse_message(err, expected);
        }
    }

    // EVENT header, twelve daily scalars and two counted five-class vectors.
    const WATER: usize = 15 + 12 * 8 + 2 * (4 + 5 * 8);
    const MASS: usize = WATER + 4 + 24 * 8;
    const STEPS: usize = MASS + 4 + 24 * 8;
    const FIRST: usize = STEPS + 4;

    #[test]
    fn interval_framing_and_padding_are_checked_before_reporting() {
        for i in [WATER, MASS] {
            reject_day(60, |p| put_u32_at(p, i, 23), "24 slots");
        }
        for count in [863, 865] {
            reject_day(60, |p| put_u32_at(p, STEPS, count), "interval count");
        }
        reject_day(60, |p| p.truncate(FIRST + 864 * 8 - 1), "truncated payload");
        reject_day(60, |p| p.push(0), "payload has trailing bytes");
        for day in [1, 60, 366] {
            reject_day(day, |p| put_u16_at(p, 11, 1), "unsupported payload minor");
        }
        reject_day(1, |p| p[15..23].fill(0xff), "negative HBP 2.2 daily value");
        reject_day(366, |p| p[15] = 1, "invalid Gregorian non-leap day");
        reject_day(366, |p| p.push(0), "payload has trailing bytes");
    }

    fn swap_f64(p: &mut [u8], i: usize, j: usize) {
        for b in 0..8 {
            p.swap(i + b, j + b);
        }
    }

    #[test]
    fn interval_amounts_must_match_each_hour_and_class() {
        for i in [WATER + 4, MASS + 4, FIRST, FIRST + 8] {
            for bad in [f64::INFINITY, f64::NAN] {
                reject_day(
                    60,
                    |p| p[i..i + 8].copy_from_slice(&bad.to_le_bytes()),
                    "non-finite",
                );
            }
        }
        for (i, msg) in [
            (FIRST, "negative interval water"),
            (FIRST + 8, "interval sediment"),
        ] {
            reject_day(
                60,
                |p| p[i..i + 8].copy_from_slice(&(-1_f64).to_le_bytes()),
                msg,
            );
        }
        // Day 60 exports only in hour 1. Move a whole hour, swap two
        // classes or put mass in a dry step without changing daily sums.
        for series in [WATER, MASS] {
            reject_day(
                60,
                |p| swap_f64(p, series + 4, series + 12),
                "interval totals",
            );
        }
        reject_day(
            60,
            |p| swap_f64(p, FIRST + 8, FIRST + 16),
            "interval class mass",
        );
        // Day 59 has dry and wet steps in the same hour. Move clay
        // from the last step to the first step of that hour.
        let clay = |step: usize| FIRST + (step * 6 + 1) * 8;
        reject_day(
            59,
            |p| swap_f64(p, clay(143), clay(138)),
            "interval sediment",
        );
        reject_day(
            60,
            |p| p[WATER + 4..MASS].fill(0),
            "hourly EVENT has no water",
        );
        for (scalar, msg) in [
            (4, "daily runoff volume"),
            (9, "hourly peak"),
            (10, "completed sediment mass"),
            (11, "completed sediment mass"),
        ] {
            let i = 15 + scalar * 8;
            reject_day(60, |p| p[i..i + 8].fill(0), msg);
        }
    }

    #[test]
    fn interval_low_flow_uses_unrounded_volume_for_concentrations() {
        let volume = f64::from(0.001_f32);
        let kg = 0.25 * volume;
        let mut arrays = vec![];
        for value in [volume, kg] {
            put_u32(&mut arrays, 24);
            put_f64(&mut arrays, value);
            arrays.extend([0; 23 * 8]);
        }
        put_u32(&mut arrays, 864);
        put_f64(&mut arrays, volume);
        put_f64(&mut arrays, kg);
        arrays.extend([0; 862 * 8]);
        let mut row = super::HbpRow {
            runvol: 0.001,
            peakro: volume / 3600.,
            tdet: 0.00025,
            ..Default::default()
        };
        assert_ne!(row.runvol, volume);
        let check = |row: &super::HbpRow| {
            super::read_intervals(&mut Cursor::new(&arrays, 0), row, &[0.25, 0., 0., 0., 0.])
        };
        check(&row).unwrap();
        row.runvol += super::SCALE_I64;
        assert_eq!(check(&row), Err("inconsistent daily runoff volume"));
    }

    #[test]
    fn hourly_series_end_before_groundwater() {
        let mut data = vec![];
        for value in [1.25_f64, 0.] {
            put_u32(&mut data, 24);
            for _ in 0..24 {
                data.extend(value.to_le_bytes());
            }
        }
        let mut cursor = Cursor::new(&data, 0);
        super::read_hourly(&mut cursor).unwrap();
        assert_eq!(cursor.pos, 392);
        for index in [0, 196] {
            let mut wrong = data.clone();
            wrong[index] = 23;
            assert!(super::read_hourly(&mut Cursor::new(&wrong, 0)).is_err());
            for bad in [-1., f64::INFINITY, f64::NAN] {
                let mut wrong = data.clone();
                wrong[index + 4..index + 12].copy_from_slice(&bad.to_le_bytes());
                assert!(super::read_hourly(&mut Cursor::new(&wrong, 0)).is_err());
            }
        }
        let states = 12 * (19 + 8 * 3 * 10) + 13 * (15 + 8 * 3) + 19;
        for (size, expected) in [(408, true), (17, false), (233, false)] {
            assert_eq!(
                super::historic_hourly(states + size, 3, 10, 26),
                Ok(expected)
            );
        }
        assert!(super::historic_hourly(states + 407, 3, 10, 26).is_err());
    }

    #[test]
    fn validates_minor_one_source_components() {
        let mut values = [0.0_f64; 27];
        values[2] = 2.19;
        values[26] = 0.01;
        let encode = |values: &[f64]| {
            let mut bytes = vec![1];
            bytes.extend(values.iter().flat_map(|x| x.to_le_bytes()));
            bytes
        };
        for (rain, peak) in [(0.0, 0.0), (1.0, 0.2)] {
            values[0] = rain;
            values[1] = peak;
            let bytes = encode(&values);
            let mut cursor = Cursor::new(&bytes, 0);
            assert_eq!(read_source_components(&mut cursor), Ok(Some(values)));
            assert_eq!(cursor.pos, bytes.len());
        }
        values[2] = f64::NAN;
        for bytes in [encode(&values), vec![2], vec![1, 0]] {
            assert!(read_source_components(&mut Cursor::new(&bytes, 0)).is_err());
        }
        assert_eq!(read_source_components(&mut Cursor::new(&[0], 0)), Ok(None));
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_bad_magic() {
        let path = write_temp_hbp(b"BADHBP00");
        let version = VersionInfo::new(7, 0);

        let err = match hillslope_hbp_to_columns(&path, None, &version) {
            Ok(_) => panic!("bad magic must fail"),
            Err(err) => err,
        };

        assert_parse_message(err, "bad magic");
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_unsupported_endianness() {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"WFPHBP01");
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.push(0u8); // unsupported endianness marker
        let path = write_temp_hbp(&payload);
        let version = VersionInfo::new(7, 0);

        let err = match hillslope_hbp_to_columns(&path, None, &version) {
            Ok(_) => panic!("unsupported endianness must fail"),
            Err(err) => err,
        };

        assert_parse_message(err, "unsupported endianness");
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_truncated_payload() {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"WFPHBP01");
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.push(1u8); // little endian
        let path = write_temp_hbp(&payload);
        let version = VersionInfo::new(7, 0);

        let err = match hillslope_hbp_to_columns(&path, None, &version) {
            Ok(_) => panic!("truncated header must fail"),
            Err(err) => err,
        };

        assert_parse_message(err, "truncated payload");
    }

    #[test]
    fn hillslope_hbp_to_columns_reads_schema1_fixture() {
        let bytes = build_schema1_fixture();
        let path = write_temp_hbp(&bytes);
        let version = VersionInfo::new(7, 0);

        let out =
            hillslope_hbp_to_columns(&path, None, &version).expect("schema1 fixture should parse");
        assert_eq!(out.event.len(), 1);
        assert_eq!(out.event[0], "NO EVENT");
        assert_eq!(out.julian[0], 1);
        assert_eq!(out.year[0], 2004);
    }

    #[test]
    fn gregorian_policy_omits_only_nonleap_padding() {
        for (year, days) in [
            (1, 365),
            (100, 365),
            (200, 365),
            (300, 365),
            (400, 366),
            (1900, 365),
            (2000, 366),
            (2001, 365),
        ] {
            let fixture = build_schema2_calendar_fixture(year, "wepp-gregorian-v1");
            let path = write_temp_hbp(&fixture.bytes);
            let out = hillslope_hbp_to_columns(&path, None, &VersionInfo::new(7, 0)).unwrap();
            assert_eq!(out.year.len(), days);
            assert_eq!(out.julian[days - 1] as usize, days);
            assert!(out.year.iter().all(|y| *y == year as i16));
        }
        for year in [100, 2001] {
            let fixture =
                build_schema2_calendar_fixture(year, "wepp-gregorian-legacy-centurial-v1");
            let path = write_temp_hbp(&fixture.bytes);
            let out = hillslope_hbp_to_columns(&path, None, &VersionInfo::new(7, 0)).unwrap();
            assert_eq!(out.year.len(), 366, "legacy conversion remains unchanged");
        }
    }

    #[test]
    fn gregorian_padding_is_validated_before_omission() {
        let mut fixture = build_schema2_calendar_fixture(100, "wepp-gregorian-v1");
        let crc_pos = schema2_row_start(&fixture, 365) + 25;
        put_u32_at(&mut fixture.bytes, crc_pos, 0);
        refresh_schema2_crc_fields(&mut fixture);
        let path = write_temp_hbp(&fixture.bytes);
        let result = hillslope_hbp_to_columns(&path, None, &VersionInfo::new(7, 0));
        match result {
            Ok(_) => panic!("corrupted padding must fail"),
            Err(error) => assert_parse_message(error, "raw payload crc mismatch"),
        }
    }

    #[test]
    fn hillslope_hbp_to_columns_reads_schema2_fixture() {
        let fixture = build_schema2_fixture();
        let path = write_temp_hbp(&fixture.bytes);
        let version = VersionInfo::new(7, 0);

        let out =
            hillslope_hbp_to_columns(&path, None, &version).expect("schema2 fixture should parse");
        assert_eq!(out.event.len(), 366);
        assert_eq!(out.event[0], "NO EVENT");
        assert_eq!(out.julian[0], 1);
        assert_eq!(out.julian[365], 366);
        assert_eq!(out.year[0], 2004);
    }

    #[test]
    fn hourly_and_source_profiles_report_the_same_daily_water_and_sediment() {
        let hourly = write_temp_hbp(include_bytes!(
            "../tests/fixtures/hourly-reporting/hourly.hbp"
        ));
        let sources = write_temp_hbp(include_bytes!(
            "../tests/fixtures/hourly-reporting/sources.hbp"
        ));
        let version = VersionInfo::new(7, 0);
        let a = hillslope_hbp_to_columns(&hourly, None, &version).unwrap();
        let b = hillslope_hbp_to_columns(&sources, None, &version).unwrap();
        assert_eq!(a.len(), 1095);
        assert_eq!(a.runvol, b.runvol);
        assert_eq!(a.gwbfv, b.gwbfv);
        assert_eq!(a.gwdsv, b.gwdsv);
        assert_eq!(a.sedcon_1, b.sedcon_1);
        assert!(a.sedcon_1.iter().any(|&x| x > 0.));
        assert!(!a.components_v3 && a.components.iter().all(Option::is_none));
        assert!(b.components_v3 && b.components.iter().any(Option::is_some));

        let src = super::routing::RoutingShard::read(&sources).unwrap();
        assert_eq!(src.decode(&sources).unwrap().1.components, b.components);
        let timed = super::routing::RoutingShard::read(&hourly).unwrap();
        let err = timed
            .decode(&hourly)
            .err()
            .expect("must preserve hourly timing");
        assert_parse_message(err, "daily or source-component HBP inputs");
    }

    #[test]
    fn weighted_routing_preserves_distinct_source_volumes() {
        use crate::hill_pass_combine::{combine_weighted_hillslope_pass_files, WeightedPassSource};
        let first = write_temp_hbp(include_bytes!("../tests/fixtures/agfields-routing/H1.hbp"));
        let second = first.with_file_name("H2.hbp");
        fs::write(
            &second,
            include_bytes!("../tests/fixtures/agfields-routing/H2.hbp"),
        )
        .unwrap();
        let target = first.with_file_name("H3.hbp");
        let mut sources = Vec::new();
        let mut expected = vec![0.0; 366];
        for (path, share) in [(&first, 0.4), (&second, 0.6)] {
            let shard = super::routing::RoutingShard::read(path).unwrap();
            let (header, columns) = shard.decode(path).unwrap();
            let area = 28800.0 * share;
            for (total, volume) in expected.iter_mut().zip(columns.runvol) {
                *total += volume * area / header.modeled_area_m2;
            }
            sources.push(WeightedPassSource {
                source_id: path.display().to_string(),
                path: path.clone(),
                represented_area_m2: area,
            });
        }
        combine_weighted_hillslope_pass_files(&sources, &target, 28800.0, "p3.cli", "ag_fields_v1")
            .unwrap();
        let result = super::routing::RoutingShard::read(&target).unwrap();
        let (header, rows) = result.decode(&target).unwrap();
        assert_eq!(header.climate_token, "p3.cli");
        assert_eq!(rows.runvol.len(), expected.len());
        assert!(expected.iter().any(|v| *v > 0.0));
        for (actual, wanted) in rows.runvol.iter().zip(expected) {
            assert!((actual - wanted).abs() < 0.51e-9);
        }
    }

    #[test]
    fn ag_fields_pass_writer_preserves_schema2_hbp_values_and_identity() {
        let fixture = build_schema2_fixture();
        let first = write_temp_hbp(&fixture.bytes);
        let second = first.parent().expect("fixture parent").join("H2.hbp");
        fs::write(&second, &fixture.bytes).expect("write second HBP fixture");
        let paths = [second.clone(), first.clone()];
        let ordinary = first.parent().unwrap().join("ordinary.pass.parquet");
        let ag_output = first.parent().unwrap().join("ag_fields.pass.parquet");
        let version = VersionInfo::new(1, 2);

        let ordinary_summary =
            hillslope_pass_files_to_parquet(&paths, &ordinary, None, &version, Some("hbp"))
                .expect("write ordinary HBP PASS parquet");
        let sources = vec![
            AgFieldsSource::new(second, 100, 2),
            AgFieldsSource::new(first, 101, 1),
        ];
        let ag_summary = ag_fields_hillslope_pass_files_to_parquet(
            &sources,
            &ag_output,
            None,
            &version,
            Some("hbp"),
        )
        .expect("write AgFields HBP PASS parquet");

        assert_eq!(ordinary_summary.rows_written, ag_summary.rows_written);
        assert_eq!(ordinary_summary.row_groups, ag_summary.row_groups);
        crate::ag_fields::assert_parquet_parity(&ordinary, &ag_output, &sources);
    }

    fn mutate_schema2_and_expect_reject(
        mut fixture: Schema2Fixture,
        expected_message: &str,
        mutate: impl FnOnce(&mut Schema2Fixture),
    ) {
        mutate(&mut fixture);
        let path = write_temp_hbp(&fixture.bytes);
        let version = VersionInfo::new(7, 0);

        let err = match hillslope_hbp_to_columns(&path, None, &version) {
            Ok(_) => panic!("schema2 mutation should fail: {expected_message}"),
            Err(err) => err,
        };
        assert_parse_message(err, expected_message);
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_schema2_bad_codec() {
        mutate_schema2_and_expect_reject(
            build_schema2_fixture(),
            "schema 2.x payload codec is unsupported",
            |fixture| {
                let block_entry_start = schema2_block_entry_start(fixture);
                fixture.bytes[block_entry_start + 28] = 2;
                refresh_schema2_crc_fields(fixture);
            },
        );
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_schema2_bad_day_slot() {
        mutate_schema2_and_expect_reject(
            build_schema2_fixture(),
            "schema 2.0 day_in_block_index must equal julian_day - 1",
            |fixture| {
                let row1_start = schema2_row_start(fixture, 1);
                put_u16_at(&mut fixture.bytes, row1_start + 15, 0);
                refresh_schema2_crc_fields(fixture);
            },
        );
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_schema2_bad_slice_bounds() {
        mutate_schema2_and_expect_reject(
            build_schema2_fixture(),
            "schema 2.x day slice exceeds raw block bounds",
            |fixture| {
                let raw_block_len =
                    read_u32_at(&fixture.bytes, schema2_block_entry_start(fixture) + 24);
                let row1_start = schema2_row_start(fixture, 1);
                put_u32_at(&mut fixture.bytes, row1_start + 21, raw_block_len);
                refresh_schema2_crc_fields(fixture);
            },
        );
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_schema2_slice_gap() {
        mutate_schema2_and_expect_reject(
            build_schema2_fixture(),
            "schema 2.x day slices must cover raw block without gaps",
            |fixture| {
                let row1_start = schema2_row_start(fixture, 1);
                let current_offset = read_u32_at(&fixture.bytes, row1_start + 17);
                put_u32_at(&mut fixture.bytes, row1_start + 17, current_offset + 1);
                refresh_schema2_crc_fields(fixture);
            },
        );
    }

    #[test]
    fn hillslope_hbp_to_columns_rejects_schema2_stored_crc() {
        mutate_schema2_and_expect_reject(
            build_schema2_fixture(),
            "payload block stored crc mismatch",
            |fixture| {
                let block_entry_start = schema2_block_entry_start(fixture);
                let stored_crc = read_u32_at(&fixture.bytes, block_entry_start + 29);
                put_u32_at(&mut fixture.bytes, block_entry_start + 29, stored_crc ^ 1);
                refresh_schema2_crc_fields(fixture);
            },
        );
    }

    #[test]
    fn schema2_fixture_has_expected_directory_shape() {
        let fixture = build_schema2_fixture();
        let first_row = schema2_row_start(&fixture, 0);
        let first_payload = EntryPayload::SchemaV2 {
            payload_block_id: read_u32_at(&fixture.bytes, first_row + 11) as usize,
            day_in_block_index: u16::from_le_bytes([
                fixture.bytes[first_row + 15],
                fixture.bytes[first_row + 16],
            ]),
            raw_payload_offset: read_u32_at(&fixture.bytes, first_row + 17) as usize,
            raw_payload_length: read_u32_at(&fixture.bytes, first_row + 21) as usize,
            raw_payload_crc32c: read_u32_at(&fixture.bytes, first_row + 25),
        };
        match first_payload {
            EntryPayload::SchemaV2 {
                payload_block_id,
                day_in_block_index,
                raw_payload_offset,
                raw_payload_length,
                raw_payload_crc32c,
            } => {
                assert_eq!(payload_block_id, 0);
                assert_eq!(day_in_block_index, 0);
                assert_eq!(raw_payload_offset, 0);
                assert!(raw_payload_length > 0);
                assert_ne!(raw_payload_crc32c, 0);
            }
            EntryPayload::SchemaV1 { .. } => unreachable!(),
        }
    }
}
