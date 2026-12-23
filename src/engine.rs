//! Exact request-weighted windows and three-valued paging decisions.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pair {
    long_minutes: usize,
    short_minutes: usize,
    burn_milli: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policy {
    slo_ppm: u32,
    fast: Pair,
    slow: Pair,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Decision {
    Firing,
    Unknown,
    Quiet,
}
use Decision::*;

fn both(a: Decision, b: Decision) -> Decision {
    match (a, b) {
        (Quiet, _) | (_, Quiet) => Quiet,
        (Firing, Firing) => Firing,
        _ => Unknown,
    }
}

fn either(a: Decision, b: Decision) -> Decision {
    match (a, b) {
        (Firing, _) | (_, Firing) => Firing,
        (Quiet, Quiet) => Quiet,
        _ => Unknown,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Counts {
    pub(crate) total: u64,
    pub(crate) errors: u64,
}

struct Window {
    size: usize,
    weight: u128,
    history: VecDeque<Counts>,
    requests: u128,
    failures: u128,
}

impl Window {
    fn push(&mut self, c: Counts) -> Decision {
        if self.history.len() == self.size {
            let removed = self.history.pop_front().unwrap();
            self.requests = self.requests.checked_sub(removed.total.into()).unwrap();
            self.failures = self.failures.checked_sub(removed.errors.into()).unwrap();
        }
        self.history.push_back(c);
        self.requests = self.requests.checked_add(c.total.into()).unwrap();
        self.failures = self.failures.checked_add(c.errors.into()).unwrap();
        // Both products fit u128 even at 43,200 × u64::MAX × 10^9. Burn above 100% errors is unreachable.
        if self.history.len() < self.size || self.requests == 0 {
            Unknown
        } else if self.failures.checked_mul(1_000_000_000).unwrap()
            > self.requests.checked_mul(self.weight).unwrap()
        {
            Firing
        } else {
            Quiet
        }
    }
}

pub(crate) struct Engine([Window; 4]);

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Evaluation {
    pub(crate) windows: [Decision; 4],
    pub(crate) dual: Decision,
    pub(crate) single: Decision,
}

impl Policy {
    /// Reject invalid limits before allocating any window history.
    pub(crate) fn engine(self) -> Result<Engine, &'static str> {
        if !(1..1_000_000).contains(&self.slo_ppm) {
            return Err("slo_ppm must be 1..999999");
        }
        for pair in [self.fast, self.slow] {
            if !(1..=43200).contains(&pair.long_minutes)
                || !(1..=pair.long_minutes).contains(&pair.short_minutes)
                || pair.burn_milli == 0
            {
                return Err(
                    "require 1 <= short_minutes <= long_minutes <= 43200 and positive burn_milli",
                );
            }
        }
        let window = |size, pair: Pair| Window {
            size,
            weight: (u128::from(1_000_000 - self.slo_ppm) * u128::from(pair.burn_milli))
                .min(1_000_000_000),
            history: VecDeque::new(),
            requests: 0,
            failures: 0,
        };
        Ok(Engine([
            window(self.fast.long_minutes, self.fast),
            window(self.fast.short_minutes, self.fast),
            window(self.slow.long_minutes, self.slow),
            window(self.slow.short_minutes, self.slow),
        ]))
    }
}

impl Engine {
    /// Call once per completed minute. Start a new engine after any gap.
    pub(crate) fn push(&mut self, c: Counts) -> Evaluation {
        let windows = self.0.each_mut().map(|w| w.push(c));
        let [a, b, c, d] = windows;
        Evaluation {
            windows,
            dual: either(both(a, b), both(c, d)),
            single: a,
        }
    }
}

#[cfg(test)]
mod tests;
