use std::fmt::{Display, Formatter};
use std::str::FromStr;
use anyhow::ensure;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConstantOrRange {
    Constant { value: f64 },
    Range { from: f64, upto: f64, }
}

impl ConstantOrRange {
    /// Forms a vector with the values based on this constant/range.
    /// For a constant, the vector will have just one element.
    /// For a range, the vector will normally have n elements. Make sure n>1.
    pub fn explode(&self, n: isize) -> anyhow::Result<Vec<f64>> {
        ensure!(n > 1, "'n' must be larger than 1, but {n} was supplied.");

        match self {
            ConstantOrRange::Constant { value } => Ok(vec![ *value ]),
            ConstantOrRange::Range { from, upto } => {
                let delta = (upto - from)/(n - 1) as f64;
                Ok((0..n).map(|v| from + (v as f64)*delta).collect())
            },
        }
    }
}

impl FromStr for ConstantOrRange {
    type Err = String;
    fn from_str(src: &str) -> Result<Self, Self::Err> {
        match src.split_once("..") {
            Some((lo, hi)) => {
                let lo = lo.parse::<f64>().map_err(|e| e.to_string())?;
                let hi = hi.parse::<f64>().map_err(|e| e.to_string())?;
                if hi < lo {
                    return Err(format!("Invalid range [{src}]: {lo} > {hi}"));
                }
                if lo == hi {
                    Ok(ConstantOrRange::Constant { value: lo })
                } else {
                    Ok(ConstantOrRange::Range { from: lo, upto: hi })
                }
            }
            None => {
                let value = src.parse::<f64>().map_err(|e| e.to_string())?;
                Ok(ConstantOrRange::Constant { value })
            }
        }
    }
}

impl Display for ConstantOrRange {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ConstantOrRange::Constant { value } => write!(f, "{value}"),
            ConstantOrRange::Range { from, upto } => write!(f, "[{from}; {upto}]"),
        }
    }
}

#[cfg(test)]
#[path = "params_test.rs"]
mod params_test;