use std::fs::File;
use std::sync::Arc;
use arrow_array::{Float64Array, Int64Array, RecordBatch, StringArray, TimestampNanosecondArray, UInt64Array};
use arrow_schema::{DataType, Field, Schema, TimeUnit};
use log::{error};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use crate::battleground::{GameState, TimelinePoint};
use crate::traits::TimestampedWithF64;

const MAX_ROWS_PER_BATCH: usize = 100_000;


pub struct PaperTradingWriter {
    schema: Arc<Schema>,
    writer: ArrowWriter<File>,
    batch: Vec<PaperTradingEvent>,
}

pub enum OrderDirection {
    Buying, Selling,
}

impl From<&OrderDirection> for String {
    fn from(value: &OrderDirection) -> Self {
        match value {
            OrderDirection::Buying => "buy".to_string(),
            OrderDirection::Selling => "sell".to_string(),
        }
    }
}

pub enum OrderState {
    New, Filled, Cancelled,
}

impl From<&OrderState> for String {
    fn from(value: &OrderState) -> Self {
        match value {
            OrderState::New => "new".to_string(),
            OrderState::Filled => "filled".to_string(),
            OrderState::Cancelled => "cancelled".to_string(),
        }
    }
}

pub struct PaperTradingOrderDetails {
    pub price: f64,
    pub size: usize,
    pub state: OrderState,
    pub direction: OrderDirection,
}

pub struct PaperTradingEvent {
    /// Timestamp in seconds
    pub ts: f64,

    pub taker_mid: Option<f64>,
    pub maker_mid: Option<f64>,
    pub taker_pos: isize,
    pub taker_cash: f64,
    pub taker_pnl: f64,
    pub maker_pnl: f64,

    pub order: Option<PaperTradingOrderDetails>,
}

impl PaperTradingWriter {
    pub fn new(parquet_file: &str) -> anyhow::Result<Self> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("ts",          DataType::Timestamp(TimeUnit::Nanosecond, None), false),

            Field::new("taker_mid",   DataType::Float64, true),
            Field::new("maker_mid",   DataType::Float64, true),
            Field::new("taker_pos",   DataType::Int64, false),
            Field::new("taker_cash",  DataType::Float64, false),
            Field::new("taker_pnl",   DataType::Float64, false),
            Field::new("maker_pnl",   DataType::Float64, false),

            Field::new("order_px",    DataType::Float64, true),
            Field::new("order_sz",    DataType::UInt64, true),
            Field::new("order_state", DataType::Utf8, true),
            Field::new("order_dir",   DataType::Utf8, true),
        ]));

        let file = File::create(parquet_file)?;

        let props = WriterProperties::builder()
            .set_max_row_group_row_count(Some(MAX_ROWS_PER_BATCH))
            .set_write_batch_size(MAX_ROWS_PER_BATCH)
            .build();

        let writer = ArrowWriter::try_new(
            file,
            schema.clone(),
            Some(props),
        )?;

        Ok(PaperTradingWriter {
            schema,
            writer,
            batch: Vec::with_capacity(MAX_ROWS_PER_BATCH),
        })
    }

    pub fn log(
        &mut self,
        md: &TimelinePoint,
        game_state: &GameState,
        mb_order_details: Option<PaperTradingOrderDetails>,
    ) -> anyhow::Result<()> {
        let event = PaperTradingEvent {
            ts: game_state.ts_ptr.unwrap_or(md.get_time()),
            taker_mid: md.mb_taker_mid,
            maker_mid: md.mb_maker_mid,
            taker_pos: game_state.taker_pos,
            taker_cash: game_state.taker_cash,
            taker_pnl: game_state.get_taker_pnl(),
            maker_pnl: game_state.get_maker_pnl(),
            order: mb_order_details,
        };
        self.batch.push(event);
        if self.batch.len() >= MAX_ROWS_PER_BATCH {
            self.flush()?;
        }
        Ok(())
    }

    fn extract_order_fields<R>(
        orders: &Vec<&Option<PaperTradingOrderDetails>>,
        getter: fn(&PaperTradingOrderDetails) -> R,
    ) -> Vec<Option<R>> {
        orders.iter().map(|mb_v| match mb_v {
            Some(v) => Some(getter(v)),
            None => None,
        }).collect()
    }

    fn flush(&mut self) -> anyhow::Result<()> {
        let tss =  TimestampNanosecondArray::from(
            self.batch.iter().map(|v| (v.ts*1e9) as i64).collect::<Vec<i64>>()
        );

        let taker_mids =  Float64Array::from(self.batch.iter().map(|v| v.taker_mid).collect::<Vec<_>>());
        let maker_mids =  Float64Array::from(self.batch.iter().map(|v| v.maker_mid).collect::<Vec<_>>());
        let taker_poss =  Int64Array::from(self.batch.iter().map(|v| v.taker_pos as i64).collect::<Vec<_>>());
        let taker_cash =  Float64Array::from(self.batch.iter().map(|v| v.taker_cash).collect::<Vec<_>>());
        let taker_pnls =  Float64Array::from(self.batch.iter().map(|v| v.taker_pnl).collect::<Vec<_>>());
        let maker_pnls =  Float64Array::from(self.batch.iter().map(|v| v.maker_pnl).collect::<Vec<_>>());

        let orders: Vec<&Option<PaperTradingOrderDetails>> = self.batch.iter().map(|v| &v.order).collect::<Vec<_>>();
        let order_pxs =  Float64Array::from(Self::extract_order_fields(&orders, |v| v.price));
        let order_szs =  UInt64Array::from(Self::extract_order_fields(&orders, |v| v.size as u64));
        let order_states = StringArray::from(Self::extract_order_fields(&orders, |v| Into::<String>::into(&v.state)));
        let order_dirs   = StringArray::from(Self::extract_order_fields(&orders, |v| Into::<String>::into(&v.direction)));

        let batch = RecordBatch::try_new(
            self.schema.clone(),
            vec![
                Arc::new(tss),

                Arc::new(taker_mids),
                Arc::new(maker_mids),
                Arc::new(taker_poss),
                Arc::new(taker_cash),
                Arc::new(taker_pnls),
                Arc::new(maker_pnls),

                Arc::new(order_pxs),
                Arc::new(order_szs),
                Arc::new(order_states),
                Arc::new(order_dirs),
            ],
        )?;
        self.writer.write(&batch)?;
        self.batch.clear();
        Ok(())
    }
}

impl Drop for PaperTradingWriter {
    fn drop(&mut self) {
        if self.batch.len() > 0 {
            match self.flush() {
                Err(e) => {
                    error!("Failed to flush the last buffer cleanly: {}", e);
                }
                _ => {}
            }
        }
        match self.writer.finish() {
            Err(e) => {
                error!("Failed to close parquet writer cleanly: {}", e);
            }
            _ => {}
        }
    }
}
