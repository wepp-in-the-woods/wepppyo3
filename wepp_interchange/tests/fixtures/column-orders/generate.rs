use arrow_array::{ArrayRef, Date32Array, Float64Array, Int32Array, RecordBatch, StringArray};
use parquet::arrow::ArrowWriter;
use std::{fs::File, sync::Arc};

fn main() {
    let batch = RecordBatch::try_from_iter([
        ("id", Arc::new(Int32Array::from(vec![1, 2])) as ArrayRef),
        ("date", Arc::new(Date32Array::from(vec![0, 1]))),
        ("level", Arc::new(StringArray::from(vec!["hill", "ofe"]))),
        (
            "depth",
            Arc::new(Float64Array::from(vec![Some(1.25), None])),
        ),
    ])
    .unwrap();
    let mut writer =
        ArrowWriter::try_new(File::create("mixed.parquet").unwrap(), batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    println!(
        "{:?}",
        writer.close().unwrap().file_metadata().column_orders()
    );
}
