///
/// Collecting the results of a run and writing them out as a CSV file
/// 
use serde::Serialize;
use crate::battleground::GameResults;
use crate::taker::DemoTakerAlgo;

#[derive(Serialize)]
struct CSVRecord {
    latency_usec: f64,
    min_mispricing_to_trade_bps: f64,
    taker_fee_bps: f64,
    maker_fee_bps: f64,
    taker_pnl: f64,
    maker_pnl: f64,
}

pub(crate) fn write_out_csv(
    results: &Vec<GameResults>,
    algos: &Vec<DemoTakerAlgo>,
    file_name: &str,
) -> anyhow::Result<()>
{
    let mut csv_writer = csv::Writer::from_path(file_name)?;
    for (algo, result) in algos.iter().zip(results.iter()) {
        csv_writer.serialize(CSVRecord {
            latency_usec: algo.latency*1e6,
            min_mispricing_to_trade_bps: algo.min_mispricing_to_trade_bps,
            taker_fee_bps: algo.fees.taker_fee_bps,
            maker_fee_bps: algo.fees.maker_fee_bps,
            taker_pnl: result.taker_pnl,
            maker_pnl: result.maker_pnl,
        })?;
    }
    csv_writer.flush()?;
    Ok(())
}