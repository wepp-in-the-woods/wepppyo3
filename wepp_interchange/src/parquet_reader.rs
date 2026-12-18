//! Shared metadata boundary for Arrow 53. The workspace SWAT crates constrain
//! chrono below the minimum for Arrow 57. Remove this bridge when those pins
//! move together. Only the outer FileMetaData and ColumnOrder need special
//! handling. Arrow still decodes schema elements, row groups and all pages.
use crate::errors::InterchangeError;
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};
use parquet::basic::{ColumnOrder, LogicalType, SortOrder, Type};
use parquet::errors::{ParquetError, Result};
use parquet::file::metadata::{
    FileMetaData, ParquetMetaData, ParquetMetaDataReader, RowGroupMetaData,
};
use parquet::file::reader::ChunkReader;
use parquet::format::{KeyValue, RowGroup, SchemaElement};
use parquet::schema::types::{from_thrift, SchemaDescriptor};
use parquet::thrift::TSerializable;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use thrift::protocol::{TCompactInputProtocol, TInputProtocol, TType};

pub(crate) fn open(
    path: &Path,
) -> std::result::Result<ParquetRecordBatchReaderBuilder<File>, InterchangeError> {
    let file = File::open(path).map_err(|e| InterchangeError::io(path, e))?;
    let metadata = metadata(&file).map_err(|e| at(path, e))?;
    Ok(ParquetRecordBatchReaderBuilder::new_with_metadata(
        file, metadata,
    ))
}

// WAT and AshPost expose metadata failures as ValueError. Other readers
// retain their existing InterchangeError mapping at the Python boundary.
pub(crate) fn open_py(path: &Path) -> pyo3::PyResult<ParquetRecordBatchReaderBuilder<File>> {
    use pyo3::exceptions::{PyOSError, PyValueError};
    open(path).map_err(|error| match error {
        InterchangeError::Io { .. } => PyOSError::new_err(error.display_message()),
        _ => PyValueError::new_err(error.display_message()),
    })
}

pub(crate) fn at(path: &Path, cause: impl std::fmt::Display) -> InterchangeError {
    InterchangeError::Parquet(format!("{}: {cause}", path.display()))
}

fn invalid(message: &str) -> ParquetError {
    ParquetError::General(format!("Invalid Parquet footer: {message}"))
}

pub(crate) fn metadata(file: &File) -> Result<ArrowReaderMetadata> {
    let mut footer = [0; 8]; // Parquet u32 metadata length + four-byte magic
    let end = file
        .metadata()?
        .len()
        .checked_sub(footer.len() as u64)
        .ok_or_else(|| invalid("truncated trailer"))?;
    file.get_read(end)?.read_exact(&mut footer)?;
    let len = ParquetMetaDataReader::decode_footer(&footer)?;
    let start = end
        .checked_sub(len as u64)
        .filter(|&offset| offset >= 4)
        .ok_or_else(|| invalid("metadata length exceeds file"))?;
    let bytes = file.get_bytes(start, len)?;
    let metadata = decode(&mut TCompactInputProtocol::new(bytes.as_ref()))?;
    ArrowReaderMetadata::try_new(Arc::new(metadata), ArrowReaderOptions::default())
}

fn structs<P: TInputProtocol, T>(p: &mut P, read: impl Fn(&mut P) -> Result<T>) -> Result<Vec<T>> {
    let list = p.read_list_begin()?;
    if list.element_type != TType::Struct || list.size < 0 {
        return Err(invalid("expected list of structures"));
    }
    let mut items = Vec::new();
    for _ in 0..list.size {
        items.push(read(p)?);
    }
    p.read_list_end()?;
    Ok(items)
}

#[derive(Clone, Copy)]
enum Order {
    TypeDefined,
    Ieee754,
}

// parquet.thrift ColumnOrder is a union of empty structs. Reject malformed
// or unsupported variants instead of treating them as legacy signed order.
fn order(p: &mut impl TInputProtocol) -> Result<Order> {
    p.read_struct_begin()?;
    let field = p.read_field_begin()?;
    let kind = match (field.id, field.field_type) {
        (Some(1), TType::Struct) => Order::TypeDefined,
        (Some(2), TType::Struct) => Order::Ieee754,
        _ => return Err(invalid("unknown ColumnOrder variant")),
    };
    p.read_struct_begin()?;
    if p.read_field_begin()?.field_type != TType::Stop {
        return Err(invalid("nonempty ColumnOrder variant"));
    }
    p.read_struct_end()?;
    p.read_field_end()?;
    if p.read_field_begin()?.field_type != TType::Stop {
        return Err(invalid("multiple ColumnOrder variants"));
    }
    p.read_struct_end()?;
    Ok(kind)
}

// Field IDs from parquet-format FileMetaData. Thrift permits arbitrary order.
fn decode(p: &mut impl TInputProtocol) -> Result<ParquetMetaData> {
    let (mut version, mut schema, mut rows, mut groups) = (None, None, None, None);
    let (mut kv, mut writer, mut orders) = (None, None, None);
    p.read_struct_begin()?;
    loop {
        let field = p.read_field_begin()?;
        match (field.id, field.field_type) {
            (_, TType::Stop) => break,
            (Some(1), TType::I32) => version = Some(p.read_i32()?),
            (Some(2), TType::List) => {
                schema = Some(structs(p, |p| {
                    Ok(SchemaElement::read_from_in_protocol(p)?)
                })?)
            }
            (Some(3), TType::I64) => rows = Some(p.read_i64()?),
            (Some(4), TType::List) => {
                groups = Some(structs(p, |p| Ok(RowGroup::read_from_in_protocol(p)?))?)
            }
            (Some(5), TType::List) => {
                kv = Some(structs(p, |p| Ok(KeyValue::read_from_in_protocol(p)?))?)
            }
            (Some(6), TType::String) => writer = Some(p.read_string()?),
            (Some(7), TType::List) => orders = Some(structs(p, order)?),
            (Some(1..=7), _) => return Err(invalid("wrong metadata field type")),
            _ => p.skip(field.field_type)?,
        }
        p.read_field_end()?;
    }
    p.read_struct_end()?;
    let schema = schema
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("missing schema"))?;
    let root = from_thrift(&schema)?;
    if !root.is_group() {
        return Err(invalid("expected a schema group"));
    }
    let descriptor = Arc::new(SchemaDescriptor::new(root));
    let orders = if let Some(orders) = orders {
        if orders.len() != descriptor.num_columns() {
            return Err(invalid("ColumnOrder count differs from leaf count"));
        }
        let mut resolved = Vec::with_capacity(orders.len());
        for (order, col) in orders.into_iter().zip(descriptor.columns()) {
            let sort = match order {
                Order::TypeDefined => ColumnOrder::get_sort_order(
                    col.logical_type(),
                    col.converted_type(),
                    col.physical_type(),
                ),
                // Arrow 53 cannot model IEEE total order. Mark its sort
                // semantics unknown, so no extrema-based shortcut uses them.
                Order::Ieee754
                    if matches!(col.physical_type(), Type::FLOAT | Type::DOUBLE)
                        || col.logical_type() == Some(LogicalType::Float16) =>
                {
                    SortOrder::UNDEFINED
                }
                Order::Ieee754 => return Err(invalid("IEEE order on a non-floating column")),
            };
            resolved.push(ColumnOrder::TYPE_DEFINED_ORDER(sort));
        }
        Some(resolved)
    } else {
        None
    };
    let groups = groups
        .ok_or_else(|| invalid("missing row groups"))?
        .into_iter()
        .map(|group| RowGroupMetaData::from_thrift(descriptor.clone(), group))
        .collect::<Result<Vec<_>>>()?;
    let rows = rows.ok_or_else(|| invalid("missing row count"))?;
    let count = groups.iter().try_fold(0i64, |n, group| {
        (group.num_rows() >= 0)
            .then(|| n.checked_add(group.num_rows()))
            .flatten()
    });
    if count != Some(rows) {
        return Err(invalid("row count differs from row groups"));
    }
    let file = FileMetaData::new(
        version.ok_or_else(|| invalid("missing version"))?,
        rows,
        writer,
        kv,
        descriptor,
        orders,
    );
    Ok(ParquetMetaData::new(file, groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_order_requires_one_complete_supported_struct() {
        // Compact protocol uses upper nibble for field delta, lower for
        // type (12 = struct). Each zero terminates one enclosing struct.
        for malformed in [
            &[0][..],
            &[0x2c, 0],
            &[0x1c, 0, 0x1c, 0, 0],
            &[0x2c, 0x1c, 0, 0, 0],
            &[0x3c, 0, 0],
        ] {
            assert!(order(&mut TCompactInputProtocol::new(malformed)).is_err());
        }
    }
}
