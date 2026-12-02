use crate::battleground::{Fees, Order, TakerAlgo, TakerDecision};

pub struct DemoTakerAlgo {
    /// Order placement latency in seconds
    pub latency: f64,

    /// Minimal mispricing (in bps) that is required to take a long or short position.
    pub min_mispricing_to_trade_bps: f64,

    pub fees: Fees,
}

impl TakerAlgo for DemoTakerAlgo {
    fn taker_logic(&mut self, taker_mid: f64, maker_mid: f64, taker_pos: isize) -> TakerDecision {
        let price_to_go_long  = maker_mid * (1.0 + 1e-4*self.min_mispricing_to_trade_bps);
        let price_to_go_short = maker_mid * (1.0 - 1e-4*self.min_mispricing_to_trade_bps);

        let mut target_pos: Option<isize> = None;
        if taker_mid >= price_to_go_long && taker_pos < 1 {
            target_pos = Some(1);
        } else if taker_mid <= price_to_go_short && taker_pos > -1 {
            target_pos = Some(-1);
        } else {
            if (taker_pos > 0 && taker_mid < maker_mid) || (taker_pos < 0 && taker_mid > maker_mid) {
                target_pos = Some(0);
            }
        }

        if let Some(target_pos) = target_pos {
            TakerDecision::AggressiveOrder {
                latency: self.latency,
                order: Order {
                    delta_size: target_pos - taker_pos,
                    price: maker_mid,
                }
            }
        } else {
            TakerDecision::Wait
        }
    }

    fn get_fees(&self) -> &Fees {
        &self.fees
    }
}