use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::parquet::reader as parquet_reader;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use time::OffsetDateTime;

const SUPPORTED_EXTENSIONS: [&str; 7] = [
    ".nodb", ".tsv", ".csv", ".tif", ".parquet", ".json", ".geojson",
];

pub fn catalog_scan(py: Python<'_>, base: &Path) -> Vec<PyObject> {
    // Filesystem traversal and Parquet metadata reads can block on NFS. Keep
    // the interpreter available to serving-process heartbeat threads.
    let entries = py.allow_threads(|| build_catalog(base));
    entries
        .into_iter()
        .map(|entry| entry.into_pydict(py))
        .collect()
}

fn build_catalog(base: &Path) -> Vec<CatalogEntry> {
    let mut entries: Vec<CatalogEntry> = Vec::new();
    for path in iter_catalog_files(base, None) {
        if let Some(entry) = build_entry(base, &path, None) {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

fn build_entry(base: &Path, path: &Path, catalog_path: Option<&str>) -> Option<CatalogEntry> {
    let suffix = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| format!(".{}", s.to_lowercase()))?;
    if !SUPPORTED_EXTENSIONS.contains(&suffix.as_str()) {
        return None;
    }

    let stat = match path.metadata() {
        Ok(metadata) => metadata,
        Err(error) => {
            // The file disappeared after discovery. It no longer has a
            // size or modification time for a catalog entry.
            eprintln!("catalog_scan: {}: {error}", path.display());
            return None;
        }
    };

    let base_len = base.to_string_lossy().len() + 1;
    let rel_path = if let Some(catalog_path) = catalog_path {
        catalog_path.to_string()
    } else if let Ok(rel) = path.strip_prefix(base) {
        rel.to_string_lossy().to_string()
    } else {
        path.to_string_lossy()
            .get(base_len..)
            .unwrap_or("")
            .to_string()
    };

    let entry = CatalogEntry {
        path: rel_path.replace(std::path::MAIN_SEPARATOR, "/"),
        extension: suffix.clone(),
        size_bytes: stat.len(),
        modified: format_timestamp(stat.modified().ok()),
        schema: (suffix == ".parquet").then(|| read_parquet_schema(path)),
    };

    Some(entry)
}

fn read_parquet_schema(path: &Path) -> Result<SchemaInfo, parquet::errors::ParquetError> {
    let metadata = parquet_reader::metadata(&File::open(path)?)?;
    let schema = metadata.schema();

    let mut fields = Vec::new();
    for field in schema.fields() {
        let mut info = FieldInfo {
            name: field.name().to_string(),
            r#type: data_type_to_pyarrow(field.data_type()),
            units: None,
            description: None,
        };
        if let Some(meta) = field.metadata().get("units") {
            info.units = Some(meta.clone());
        }
        if let Some(meta) = field.metadata().get("description") {
            info.description = Some(meta.clone());
        }
        fields.push(info);
    }
    Ok(SchemaInfo { fields })
}

fn data_type_to_pyarrow(data_type: &arrow_schema::DataType) -> String {
    use arrow_schema::DataType;
    match data_type {
        DataType::Date32 => "date32[day]".to_string(),
        DataType::Int8 => "int8".to_string(),
        DataType::Int16 => "int16".to_string(),
        DataType::Int32 => "int32".to_string(),
        DataType::Int64 => "int64".to_string(),
        DataType::UInt8 => "uint8".to_string(),
        DataType::UInt16 => "uint16".to_string(),
        DataType::UInt32 => "uint32".to_string(),
        DataType::UInt64 => "uint64".to_string(),
        DataType::Float16 => "halffloat".to_string(),
        DataType::Float32 => "float".to_string(),
        DataType::Float64 => "double".to_string(),
        DataType::Utf8 => "string".to_string(),
        DataType::LargeUtf8 => "large_string".to_string(),
        DataType::Boolean => "bool".to_string(),
        other => format!("{other:?}"),
    }
}

fn format_timestamp(time: Option<SystemTime>) -> String {
    let time = time.unwrap_or(SystemTime::UNIX_EPOCH);
    let datetime: OffsetDateTime = time.into();
    let datetime = datetime.to_offset(time::UtcOffset::UTC);
    let micros = datetime.microsecond();
    if micros == 0 {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
            datetime.year(),
            u8::from(datetime.month()),
            datetime.day(),
            datetime.hour(),
            datetime.minute(),
            datetime.second(),
        )
    } else {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}+00:00",
            datetime.year(),
            u8::from(datetime.month()),
            datetime.day(),
            datetime.hour(),
            datetime.minute(),
            datetime.second(),
            micros,
        )
    }
}

#[derive(Debug)]
struct FieldInfo {
    name: String,
    r#type: String,
    units: Option<String>,
    description: Option<String>,
}

#[derive(Debug)]
struct SchemaInfo {
    fields: Vec<FieldInfo>,
}

#[derive(Debug)]
struct CatalogEntry {
    path: String,
    extension: String,
    size_bytes: u64,
    modified: String,
    schema: Option<Result<SchemaInfo, parquet::errors::ParquetError>>,
}

impl CatalogEntry {
    fn into_pydict(self, py: Python<'_>) -> PyObject {
        let dict = PyDict::new_bound(py);
        dict.set_item("path", &self.path).unwrap();
        dict.set_item("extension", self.extension).unwrap();
        dict.set_item("size_bytes", self.size_bytes).unwrap();
        dict.set_item("modified", self.modified).unwrap();
        match self.schema {
            Some(Ok(schema)) => dict.set_item("schema", schema.into_pydict(py)).unwrap(),
            Some(Err(error)) => dict
                .set_item("schema_error", format!("{}: {error}", self.path))
                .unwrap(),
            None => (),
        }
        dict.into_py(py)
    }
}

impl SchemaInfo {
    fn into_pydict(self, py: Python<'_>) -> PyObject {
        let dict = PyDict::new_bound(py);
        let mut field_entries: Vec<PyObject> = Vec::new();
        for field in self.fields {
            field_entries.push(field.into_pydict(py));
        }
        dict.set_item("fields", field_entries).unwrap();
        dict.into_py(py)
    }
}

impl FieldInfo {
    fn into_pydict(self, py: Python<'_>) -> PyObject {
        let dict = PyDict::new_bound(py);
        dict.set_item("name", self.name).unwrap();
        dict.set_item("type", self.r#type).unwrap();
        if let Some(units) = self.units {
            dict.set_item("units", units).unwrap();
        }
        if let Some(description) = self.description {
            dict.set_item("description", description).unwrap();
        }
        dict.into_py(py)
    }
}

fn iter_catalog_files(base: &Path, directory: Option<&Path>) -> Vec<PathBuf> {
    let start = directory.unwrap_or(base);
    let mut stack: Vec<PathBuf> = vec![start.to_path_buf()];
    let mut visited_paths: HashSet<PathBuf> = HashSet::new();
    let mut visited_real_dirs: HashSet<PathBuf> = HashSet::new();
    let mut files: Vec<PathBuf> = Vec::new();

    while let Some(current) = stack.pop() {
        let resolved_current = match current.canonicalize() {
            Ok(path) => path,
            Err(_) => continue,
        };
        if visited_paths.contains(&current) {
            continue;
        }
        visited_paths.insert(current.clone());

        if is_refresh_record(base, &current)
            || is_refresh_record(base, &resolved_current)
            || !is_allowed_target(base, &resolved_current)
        {
            continue;
        }

        let is_symlink_dir = current
            .symlink_metadata()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        if !is_symlink_dir {
            if visited_real_dirs.contains(&resolved_current) {
                continue;
            }
            visited_real_dirs.insert(resolved_current.clone());
        }

        let read_dir = match fs::read_dir(&current) {
            Ok(dir) => dir,
            Err(_) => continue,
        };
        for entry in read_dir.flatten() {
            let entry_path = entry.path();
            if is_refresh_record(base, &entry_path) {
                continue;
            }
            let resolved_entry = match entry_path.canonicalize() {
                Ok(path) => path,
                Err(_) => continue,
            };

            if is_refresh_record(base, &resolved_entry) {
                continue;
            }

            let file_type = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };

            if file_type.is_dir() {
                stack.push(entry_path);
                continue;
            }

            if file_type.is_symlink() {
                if resolved_entry.is_dir() {
                    if !is_allowed_target(base, &resolved_entry) {
                        continue;
                    }
                    if visited_real_dirs.contains(&resolved_entry) {
                        continue;
                    }
                    stack.push(entry_path);
                    continue;
                }
                if !resolved_entry.is_file() {
                    continue;
                }
            }

            if resolved_entry.is_file() && is_allowed_target(base, &resolved_entry) {
                files.push(entry_path);
            }
        }
    }

    files
}

fn is_refresh_record(base: &Path, path: &Path) -> bool {
    // Nested project records and parent-backed aliases are also maintenance,
    // while similarly named ordinary assets remain queryable.
    let owner = find_parent_run_root(base).unwrap_or_else(|| base.to_path_buf());
    let Ok(relative) = path.strip_prefix(owner) else {
        return false;
    };
    let parts: Vec<_> = relative.components().collect();
    parts
        .windows(2)
        .any(|pair| pair[0].as_os_str() == "_query_engine" && pair[1].as_os_str() == "refresh")
}

fn is_allowed_target(base: &Path, target: &Path) -> bool {
    if is_within_directory(base, target) {
        return true;
    }
    if let Some(parent_root) = find_parent_run_root(base) {
        return is_within_directory(&parent_root, target);
    }
    false
}

fn is_within_directory(base: &Path, target: &Path) -> bool {
    target.strip_prefix(base).is_ok()
}

fn find_parent_run_root(base: &Path) -> Option<PathBuf> {
    let parts: Vec<&std::ffi::OsStr> = base.iter().collect();
    let mut idx: Option<usize> = None;
    for (i, part) in parts.iter().enumerate() {
        if part == &std::ffi::OsStr::new("_pups") {
            idx = Some(i);
            break;
        }
    }
    let idx = idx?;
    if idx == 0 {
        return None;
    }
    Some(parts[..idx].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrow_support::{BoxedArray, Chunk};
    use crate::parquet::write_single_chunk;
    use arrow_schema::{DataType, Field, Schema};
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(stem: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock before epoch")
            .as_nanos();
        path.push(format!("wepp_interchange_catalog_{stem}_{nanos}.parquet"));
        path
    }

    #[test]
    fn refresh_records_are_not_query_datasets() {
        let base = temp_path("refresh");
        let paths = [
            "_query_engine/refresh/status.json",
            "_query_engine/refresh/requests/request.json",
            "_pups/omni/scenarios/test/_query_engine/refresh/status.json",
            "_query_engine/refresh_other/keep.json",
            "soils/refresh/keep.json",
            "soils/data.json",
        ];
        for name in paths {
            let path = base.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "{}").unwrap();
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                base.join("_query_engine/refresh/status.json"),
                base.join("aliased-status.json"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                base.join("_query_engine/refresh"),
                base.join("aliased-refresh"),
            )
            .unwrap();
        }
        let entries = build_catalog(&base);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.path.as_str())
                .collect::<Vec<_>>(),
            vec![
                "_query_engine/refresh_other/keep.json",
                "soils/data.json",
                "soils/refresh/keep.json",
            ]
        );
        assert!(base.join("_query_engine/refresh/status.json").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn mixed_orders_preserve_nullable_values_and_disable_unknown_extrema() {
        use arrow_array::{Array, Float64Array};
        use parquet::basic::SortOrder;
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/column-orders/mixed.parquet");
        let reader = parquet_reader::open(&path).unwrap();
        let footer = reader.metadata().file_metadata();
        assert_eq!(footer.column_order(0).sort_order(), SortOrder::SIGNED);
        assert_eq!(footer.column_order(3).sort_order(), SortOrder::UNDEFINED);
        let batch = reader.build().unwrap().next().unwrap().unwrap();
        let depth = batch
            .column(3)
            .as_any()
            .downcast_ref::<Float64Array>()
            .unwrap();
        assert_eq!(depth.value(0), 1.25);
        assert!(depth.is_null(1));
    }

    #[test]
    fn disappeared_after_discovery() {
        let base = temp_path("gone");
        fs::create_dir(&base).unwrap();
        let path = base.join("gone.parquet");
        fs::write(&path, []).unwrap();
        assert_eq!(iter_catalog_files(&base, None), [path.clone()]);
        fs::remove_file(&path).unwrap();
        assert!(build_entry(&base, &path, None).is_none());
        let error = parquet_reader::open(&path)
            .err()
            .expect("missing input")
            .display_message();
        assert!(error.contains("gone.parquet"));
        fs::remove_dir(base).unwrap();
    }

    #[test]
    fn arrow01_catalog_schema_read_contract() {
        let mut field_meta = HashMap::new();
        field_meta.insert("units".to_string(), "mm".to_string());
        field_meta.insert("description".to_string(), "precip depth".to_string());
        let field = Field::new("precip", DataType::Float64, true).with_metadata(field_meta);
        let schema = Schema::new_with_metadata(
            vec![field],
            HashMap::from([("dataset_version".to_string(), "3.0".to_string())]),
        );
        let chunk = Chunk::new(vec![arrow_array::Float64Array::from(vec![
            Some(1.25),
            None,
        ])
        .boxed()]);

        let path = temp_path("schema");
        write_single_chunk(&path, schema, chunk).expect("write parquet");
        let schema_info = read_parquet_schema(&path).expect("schema should be readable");
        assert_eq!(schema_info.fields.len(), 1);
        let field_info = &schema_info.fields[0];
        assert_eq!(field_info.name, "precip");
        assert_eq!(field_info.r#type, "double");
        assert_eq!(field_info.units.as_deref(), Some("mm"));
        assert_eq!(field_info.description.as_deref(), Some("precip depth"));

        std::fs::remove_file(path).expect("cleanup parquet");
    }
}
