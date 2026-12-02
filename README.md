# A Battle of Prices

## What is this?

This is a toy simulator which estimates how good prices are relative to each other by playing a variant of taker/maker game.
The program runs a simulation for a number of cases, where each case/sample defines the parameters of the game: fees, latency, mispricing.
The output is either a report showing how did the P&L of taker/maker depend on the parameters or a timeline of trading for a single configuration.

Disclaimer: the code probably contains a host of bugs I am yet to notice, and it really is just a toy, so it is not to be used for anything serious.  

## The game

The basic idea is that a taker is looking at the mispricing between its price and the marker's price.
If the maker's price is too high, the taker tries to sell at it. If it is too low - the taker buys at it.
The taker's position is -1, 0, or +1 (the maker's position is mirrored).
When the taker has a non-zero position and the conviction is flipped but the threshold to flip position is not yet reached - the position is flattened.

Trades do not happen immediately, however. The taker sends out an order, and it takes some time for it to reach the maker.
If the maker does not like the price anymore - there will be no trade.

## Building it

You will need [Rust](https://rust-lang.org/) for this:
```bash
cargo build --release
```

## Running it

The source parquets must contain just two columns: "ts" (timestamp) and "mid" (the price).

### Producing a timeline of events

```bash
./target/release/battle_of_prices --maker-parquet marker-prices.parquet --taker-parquet taker-prices.parquet \
  --taker-fee-bps 2.0 --maker-fee-bps 0.2 \
  --min-mispricing-bps 2.5 --latency-usec 3000 \
  detailed-timeline --parquet-file timeline.parquet
```

If visualised, it may look like this:

![A timeline of events](./docs/timeline.png)


### Producing a report

... while varying both latency and the minimal required mispricing:

```bash
./target/release/battle_of_prices --maker-parquet marker-prices.parquet --taker-parquet taker-prices.parquet \
  --taker-fee-bps 2.0 --maker-fee-bps 0.2 \
  --min-mispricing-bps 1.3..5 --latency-usec 1..100000 \
  report --csv-file output.csv
```

Note that `x..y` notation is possible for all numerical parameters to explore a range of values.

If visualised, the output may look like this:

![2D surface of taker PnL vs two parameters](./docs/surface.png)

If you are curious, in the plot above the maker's price is identical to the taker's price apart from being artificially
slowed down by 50 milliseconds sharp. This simulates a failure of a fast long-distance line where there is no readily
available good alternative.

Hint: in python, [plotly](https://plotly.com/) is a pretty good choice for visualisation.

## Afterword

I wrote this code last Saturday by hand. I could have used an AI for that, but I did not.
Not because an AI could not have written it (of course it could), but there is a pleasure in writing software directly,
exploring the ideas as you go, seeing an immediate reaction. And pleasure is what weekends are for.

P.S. Here is an inspirational yet totally fictitious paper P&L chart:

![Paper P&L](./docs/pnl.png)