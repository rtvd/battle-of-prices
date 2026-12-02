use crate::paper_trading_writer::{OrderDirection, OrderState, PaperTradingOrderDetails, PaperTradingWriter};
use crate::traits::TimestampedWithF64;

#[derive(Debug, Clone, Copy, PartialEq)]
/// The point on a market data timeline which provides the prices of both a taker and a maker.
/// The prices will stay until the following update on the timeline.
pub struct TimelinePoint {
    pub ts: f64,
    pub mb_taker_mid: Option<f64>,
    pub mb_maker_mid: Option<f64>,
}

impl TimestampedWithF64 for TimelinePoint {
    fn get_time(&self) -> f64 {
        self.ts
    }
}

#[derive(Debug, Copy, Clone)]
/// An aggressive limit order issued by the taker.
/// It can take some time for the order to reach the maker.
pub struct Order {
    /// How much to trade? Positive to buy, negative to sell.
    pub delta_size: isize,

    /// At which price?
    pub price: f64,
}

impl Order {
    fn as_order_log_details(&self) -> PaperTradingOrderDetails {
        let direction = if self.delta_size > 0 {
            OrderDirection::Buying
        } else {
            OrderDirection::Selling
        };
        PaperTradingOrderDetails {
            price: self.price,
            size: self.delta_size.abs() as usize,
            state: OrderState::New,
            direction,
        }
    }
}

#[derive(Debug)]
pub enum TakerDecision {
    Wait,
    AggressiveOrder {
        latency: f64,
        order: Order,
    },
}

#[derive(Copy, Clone)]
pub struct Fees {
    pub taker_fee_bps: f64,
    pub maker_fee_bps: f64,
}

pub(crate) trait TakerAlgo {
    fn taker_logic(&mut self, taker_mid: f64, maker_mid: f64, taker_pos: isize) -> TakerDecision;

    fn get_fees(&self) -> &Fees;
}

#[derive(Default)]
/// The current state of the game from the perspective of the taker
pub struct GameState {
    pub taker_pos: isize,
    pub taker_cash: f64,
    pub maker_cash: f64,

    /// time pointer, unless only starting
    pub ts_ptr: Option<f64>,

    /// order to trade (issued by the taker), if such a decision was made
    pending_order: Option<Order>,

    /// most recent valid maker mid, if available
    mb_mr_maker_mid: Option<f64>,
}

pub struct GameResults {
    pub taker_pnl: f64,
    pub maker_pnl: f64,
}

impl GameState {
    fn is_before_next_event(&self, mb_next_md_ts: Option<f64>) -> bool {
        self.ts_ptr.zip(mb_next_md_ts).map(|(ts, next_md_ts)| ts < next_md_ts).unwrap_or(true)
    }

    pub(crate) fn get_taker_pnl(&self) -> f64 {
        let mid = self.mb_mr_maker_mid.unwrap_or_default();
        mid*(self.taker_pos as f64) + self.taker_cash
    }

    pub(crate) fn get_maker_pnl(&self) -> f64 {
        let mid = self.mb_mr_maker_mid.unwrap_or_default();
        mid*(-self.taker_pos as f64) + self.maker_cash
    }

    fn handle_pending_order(
        &mut self,
        fees: &Fees,
        maker_mid: f64,
    ) -> Option<PaperTradingOrderDetails> {
        let Some(order) = self.pending_order else { return None; };
        self.pending_order = None;

        let fill_price = maker_mid;  // TODO trade at the original price instead?

        let state;
        if (order.delta_size > 0 && order.price >= maker_mid) ||
            (order.delta_size < 0 && order.price <= maker_mid)
        {
            self.process_fill(fees, order.delta_size, fill_price);
            state = OrderState::Filled;
        } else {
            state = OrderState::Cancelled;
        }

        let direction = if order.delta_size > 0 {
            OrderDirection::Buying
        } else {
            OrderDirection::Selling
        };
        Some(PaperTradingOrderDetails {
            price: fill_price,
            size: order.delta_size.abs() as usize,
            state,
            direction,
        })
    }

    fn process_fill(&mut self, fees: &Fees, fill_delta_qty: isize, fill_price: f64) {
        let new_pos = self.taker_pos + fill_delta_qty;
        assert!(
            new_pos <= 1 && new_pos >= -1,
            "Overshooting taker's position over the [-1; 1] interval. Was: {}, changing by:{}",
            self.taker_pos, fill_delta_qty,
        );
        self.taker_pos = new_pos;
        let cash = fill_delta_qty as f64 * fill_price;
        self.taker_cash -= cash;
        self.maker_cash += cash;

        // and the fees...
        self.taker_cash -= cash.abs()*(1e-4*fees.taker_fee_bps);
        self.maker_cash -= cash.abs()*(1e-4*fees.maker_fee_bps);
    }
}


struct Participant<'a, TAlgo: TakerAlgo> {
    game_state: GameState,
    algo: &'a mut TAlgo,
}

/// The benchmarking mechanics.
pub fn do_battle<TAlgo: TakerAlgo>(
    iter: impl Iterator<Item=TimelinePoint>,
    algos: &mut Vec<TAlgo>,
    pt_writer: &mut Option<PaperTradingWriter>,
) -> anyhow::Result<Vec<GameResults>>
{
    // Preparing the default states and pointers for all configs...
    let mut participants: Vec<Participant<TAlgo>> = algos.iter_mut().map(|algo|
        Participant {
            game_state: Default::default(),
            algo,
        }
    ).collect();

    // Walking each participant down the timeline
    let mut peekable_iter = iter.peekable();
    while let Some(md) = peekable_iter.next() {
        let mb_next_md_ts = peekable_iter.peek().map(TimestampedWithF64::get_time);

        let mb_maker_mid = md.mb_maker_mid;
        if let Some(_) = mb_maker_mid {
            for Participant { game_state, .. } in participants.iter_mut() {
                game_state.mb_mr_maker_mid = mb_maker_mid;
            }
        }
        for Participant { game_state, algo } in participants.iter_mut() {
            while game_state.is_before_next_event(mb_next_md_ts) {
                //   In case the intention was to trade - do it
                if let Some(maker_mid) = mb_maker_mid {
                    if let order@Some(..) = game_state.handle_pending_order(&algo.get_fees(), maker_mid)
                        && let Some(pt_writer) = pt_writer {
                        pt_writer.log(&md, &game_state, order)?;
                    }
                }

                //   Deciding what to do next
                let decision = match (md.mb_taker_mid, mb_maker_mid) {
                    (Some(taker_mid), Some(maker_mid)) =>
                        (*algo).taker_logic(taker_mid, maker_mid, game_state.taker_pos),
                    _ => {
                        TakerDecision::Wait
                    },
                };
                
                //   Logging the paper trading event
                if let Some(pt_writer) = pt_writer {
                    let mb_order = if let TakerDecision::AggressiveOrder { order, .. } = decision {
                        Some(order.as_order_log_details())
                    } else {
                        None
                    };

                    pt_writer.log(&md, &game_state, mb_order)?
                }

                //   And updating the game state
                match decision {
                    TakerDecision::Wait => {
                        if mb_next_md_ts.is_none() {
                            // Finish with this participant in case there is no market events ahead.
                            break;
                        }
                        game_state.ts_ptr = mb_next_md_ts;
                    }
                    TakerDecision::AggressiveOrder { latency, order } => {
                        let order_placement_ts = game_state.ts_ptr.unwrap_or(md.get_time());
                        game_state.ts_ptr = Some(order_placement_ts + latency);
                        game_state.pending_order = Some(order);
                    }
                }
            }
        }
    }

    let results: Vec<GameResults> = participants.iter().map(|p| GameResults {
        taker_pnl: p.game_state.get_taker_pnl(),
        maker_pnl: p.game_state.get_maker_pnl(),
    }).collect();

    Ok(results)
}