mod parquet_reader;
mod iterators;
mod traits;
mod battleground;
mod taker;
mod params;
mod csv_report;
mod paper_trading_writer;

use std::time::Instant;
use anyhow::bail;
use log::info;
use crate::battleground::{do_battle, TimelinePoint, Fees};
use crate::iterators::{deduplicator, join_by_timestamps};
use crate::parquet_reader::{parquet_rows_reader};
use crate::taker::DemoTakerAlgo;
use crate::traits::TimestampedWithF64;
use clap::{Parser, Subcommand};
use itertools::iproduct;
use crate::csv_report::write_out_csv;
use crate::paper_trading_writer::PaperTradingWriter;
use crate::params::ConstantOrRange;

#[derive(Parser)]
struct Args {
    /// A parquet file with maker's prices
    #[arg(long)]
    maker_parquet: String,

    /// A parquet file with taker's prices
    #[arg(long)]
    taker_parquet: String,

    /// The fee (in bps) that is paid by the taker on each trade
    #[arg(long)]
    taker_fee_bps: ConstantOrRange,

    /// The fee (in bps) that is paid by the maker on each trade
    #[arg(long)]
    maker_fee_bps: ConstantOrRange,

    /// The latency of placing orders in microseconds
    #[arg(long)]
    latency_usec: ConstantOrRange,

    /// The minimal mispricing to react to (in bps)
    #[arg(long)]
    min_mispricing_bps: ConstantOrRange,

    /// The number of subdivisions where you use ranges; ≥1
    #[arg(long)]
    subdivisions: Option<isize>,

    /// Mode of operation
    #[command(subcommand)]
    mode: Mode,
}

#[derive(Subcommand)]
enum Mode {
    /// Write out results as a CSV file
    Report {
        /// The name for the output file
        #[arg(long)]
        csv_file: String,
    },

    /// Write out the timeline of paper trading as a parquet file; the search space must have only one item
    DetailedTimeline {
        #[arg(long)]
        parquet_file: String,
    },
}

fn main() -> anyhow::Result<()> {
    env_logger::builder().filter_level(log::LevelFilter::Info).init();
    let args = Args::parse();

    info!("Reading data from the following sources:");
    info!("  Maker: {}", args.maker_parquet);
    info!("  Taker: {}", args.taker_parquet);
    info!("Parameters:");
    info!("      Maker fees (bps): {}", args.maker_fee_bps);
    info!("      Taker fees (bps): {}", args.taker_fee_bps);
    info!("  Min.mispricing (bps): {}", args.min_mispricing_bps);
    info!("        Latency (usec): {}", args.latency_usec);

    let start = Instant::now();
    let src_taker = deduplicator(|v1, v2| { v1.mid == v2.mid }, parquet_rows_reader(&args.taker_parquet)?);
    let src_maker = deduplicator(|v1, v2| { v1.mid == v2.mid }, parquet_rows_reader(&args.maker_parquet)?);
    let historic_market_data = join_by_timestamps(|&taker, &maker| {
        TimelinePoint {
            ts: taker.get_time().max(maker.get_time()),
            mb_taker_mid: taker.mid,
            mb_maker_mid: maker.mid,
        }
    }, src_taker, src_maker);

    let subdivisions = args.subdivisions.unwrap_or(99);
    if subdivisions < 1 {
        bail!("The number of subdivisions must be ≥1 (not {subdivisions})");
    }
    let max_total_samples = 1_000_000;
    let mut samples: Vec<(f64, f64, f64, f64)> = Vec::new();
    for (i, sample) in iproduct!(
        args.latency_usec.explode(subdivisions + 1)?,
        args.min_mispricing_bps.explode(subdivisions + 1)?,
        args.maker_fee_bps.explode(subdivisions + 1)?,
        args.taker_fee_bps.explode(subdivisions + 1)?,
    ).enumerate() {
        if i >= max_total_samples {
            bail!("The search space is too large, more than {max_total_samples} in total.");
        }
        samples.push(sample);
    }

    info!("Search space: {} items", samples.len());

    let mut pt_writer: Option<PaperTradingWriter> = None;
    match &args.mode {
        Mode::Report { .. } => {
            info!("Mode: running a simulation and writing the report out as a CSV file.");
        }
        Mode::DetailedTimeline { parquet_file } => {
            info!("Mode: running a simulation for a single sample only and writing out the timeline of paper trading into a Parquet file.");
            if samples.len() != 1 {
                bail!("Will note generate more than one timeline. Ensure the sample space contains exactly one item.");
            }
            pt_writer = Some(PaperTradingWriter::new(parquet_file)?);
        }
    }

    let mut algos = Vec::new();
    for (
        latency_usec,
        min_mispricing_bps,
        maker_fee_bps,
        taker_fee_bps,
    ) in samples {
        algos.push(DemoTakerAlgo {
            latency: 1e-6*latency_usec,
            min_mispricing_to_trade_bps: min_mispricing_bps,
            fees: Fees { taker_fee_bps, maker_fee_bps },
        });
    };

    let results = do_battle::<_>(historic_market_data, &mut algos, &mut pt_writer)?;
    
    let duration = start.elapsed();
    info!("Duration: {:?}", duration);

    if let Mode::Report { csv_file } = &args.mode {
        info!("Writing out the report to {} ...", csv_file);
        write_out_csv(&results, &algos, &csv_file)?;
        info!("Done");
    }

    Ok(())
}