use std::fs::File;
use anyhow::Context;
use arrow_array::{Array, Float64Array, TimestampNanosecondArray};
use arrow_array::cast::__private::{DataType, TimeUnit};
use arrow_cast::cast;
use log::{error};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ProjectionMask;
use crate::traits::TimestampedWithF64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParquetRow {
    pub ts: f64,
    pub mid: Option<f64>,
}

impl TimestampedWithF64 for ParquetRow {
    fn get_time(&self) -> f64 {
        self.ts
    }
}

pub struct ParquetRows {
    reader: parquet::arrow::arrow_reader::ParquetRecordBatchReader,
    tss: Option<TimestampNanosecondArray>,
    mids: Option<Float64Array>,
    pos: usize,
    failed: bool,
}

pub fn parquet_rows_reader(path: &str) -> anyhow::Result<Box<dyn Iterator<Item=ParquetRow>>> {
    let file = File::open(path).with_context(|| format!("Failed to open parquet file '{path}'"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)
        .with_context(|| format!("Failed to read parquet metadata from '{path}'"))?;
    let parquet_schema = builder.metadata().file_metadata().schema_descr();

    let schema = builder.schema();
    let ts_idx = schema.index_of("ts").context("Column 'ts' not found")?;
    let mid_idx = schema.index_of("mid").context("Column 'mid' not found")?;

    let projection = ProjectionMask::roots(parquet_schema, [ts_idx, mid_idx]);

    let reader = builder
        .with_projection(projection)
        .with_batch_size(10_000)
        .build()
        .context("Failed to build parquet reader")?;

    Ok(Box::new(ParquetRows { reader, tss: None, mids: None, pos: 0, failed: false }))
}

impl ParquetRows {
    /// Loads the next batch. Returns `Ok(false)` when the reader is exhausted.
    fn load_next_batch(&mut self) -> anyhow::Result<bool> {
        let Some(batch_result) = self.reader.next() else {
            return Ok(false);
        };
        let batch = batch_result.context("Failed to read record batch")?;

        let tss_array = cast(
            batch.column(0),
            &DataType::Timestamp(TimeUnit::Nanosecond, Some("UTC".into())),
        ).context("Expected array of timestamps")?;
        let mids_array = cast(batch.column(1), &DataType::Float64)
            .context("Expected array of floats")?;

        let tss = tss_array.as_any().downcast_ref::<TimestampNanosecondArray>()
            .context("Timestamp column is not a nanosecond timestamp array")?
            .clone();
        let mids = mids_array.as_any().downcast_ref::<Float64Array>()
            .context("Mid column is not a float64 array")?
            .clone();
        
        self.tss = Some(tss);
        self.mids = Some(mids);
        self.pos = 0;
        Ok(true)
    }
}

impl Iterator for ParquetRows {
    type Item = ParquetRow;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        loop {
            if let (Some(tss), Some(mids)) = (&self.tss, &self.mids) {
                if self.pos < tss.len() {
                    let row = ParquetRow {
                        ts: (tss.value(self.pos) as f64)*1e-9,
                        mid: if mids.is_null(self.pos) { None } else { Some(mids.value(self.pos)) },
                    };
                    self.pos += 1;
                    return Some(row);
                }
            }

            match self.load_next_batch() {
                Ok(true) => {}
                Ok(false) => return None,
                Err(e) => {
                    // Stop iterating after the first error.
                    self.failed = true;
                    error!("Failure during iteration: {e:?}");
                    return None;
                }
            }
        }
    }
}