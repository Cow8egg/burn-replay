use super::*;

fn preset() -> Policy {
    serde_json::from_str(include_str!("../../fixtures/policy.json")).unwrap()
}

#[test]
fn golden_vectors() {
    for (from, to, errors, burn_long, burn_short, dual, single) in [
        (300, 360, 144, 144, 144, Quiet, Quiet),
        (300, 360, 145, 145, 145, Firing, Firing),
        (300, 355, 180, 165, 0, Quiet, Firing),
        (0, 360, 61, 61, 61, Firing, Quiet),
        (0, 360, 60, 60, 60, Quiet, Quiet),
    ] {
        let mut engine = preset().engine().unwrap();
        let last = (0..360)
            .map(|i| {
                engine.push(Counts {
                    total: 10_000,
                    errors: if (from..to).contains(&i) { errors } else { 0 },
                })
            })
            .last()
            .unwrap();
        assert_eq!((last.dual, last.single), (dual, single));
        for (window, tenths) in engine.0.iter().zip([burn_long, burn_short]) {
            assert_eq!(window.failures * 10_000, window.requests * tenths);
        }
    }
}

#[test]
fn weighted_aggregation() {
    let mut policy = preset();
    policy.fast = Pair {
        long_minutes: 2,
        short_minutes: 1,
        burn_milli: 1000,
    };
    let mut engine = policy.engine().unwrap();
    engine.push(Counts {
        total: 1,
        errors: 1,
    });
    let last = engine.push(Counts {
        total: 999,
        errors: 0,
    });
    assert_eq!(last.single, Quiet);
    assert_eq!(engine.0[0].failures * 1000, engine.0[0].requests);
}

#[test]
fn widest_supported_products() {
    let pair = Pair {
        long_minutes: 43200,
        short_minutes: 1,
        burn_milli: u32::MAX,
    };
    let mut engine = Policy {
        slo_ppm: 1,
        fast: pair,
        slow: pair,
    }
    .engine()
    .unwrap();
    for _ in 0..43200 {
        engine.push(Counts {
            total: u64::MAX,
            errors: u64::MAX,
        });
    }
    assert_eq!(
        engine
            .push(Counts {
                total: u64::MAX,
                errors: u64::MAX
            })
            .windows,
        [Quiet; 4]
    );
}

#[test]
fn unknown_truth_table() {
    assert_eq!(both(Quiet, Unknown), Quiet);
    assert_eq!(both(Firing, Unknown), Unknown);
    assert_eq!(either(Quiet, Unknown), Unknown);
    assert_eq!(either(Unknown, Firing), Firing);
    let mut e = preset().engine().unwrap();
    for _ in 0..360 {
        assert_eq!(
            e.push(Counts {
                total: 0,
                errors: 0
            })
            .windows,
            [Unknown; 4]
        );
    }
}

// Rescan complete slices and enumerate possible values for unknown windows.
// This oracle shares neither rolling sums nor the engine's logical operators.
fn reference(rows: &[Counts]) -> Evaluation {
    let windows = [(60, 144), (5, 144), (360, 60), (30, 60)].map(|(width, limit)| {
        if rows.len() < width {
            return Unknown;
        }
        let slice = &rows[rows.len() - width..];
        let n: u64 = slice.iter().map(|r| r.total).sum();
        let f: u64 = slice.iter().map(|r| r.errors).sum();
        if n == 0 {
            Unknown
        } else if 10_000 * f > n * limit {
            Firing
        } else {
            Quiet
        }
    });
    let mut possible = [false; 2];
    for mask in 0..16 {
        let bits = [1, 2, 4, 8].map(|bit| mask & bit != 0);
        if windows
            .iter()
            .zip(bits)
            .all(|(&d, b)| d == Unknown || b == (d == Firing))
        {
            possible[usize::from(bits[0] && bits[1] || bits[2] && bits[3])] = true;
        }
    }
    let dual = match possible {
        [true, true] => Unknown,
        [false, true] => Firing,
        [true, false] => Quiet,
        _ => unreachable!(),
    };
    Evaluation {
        windows,
        dual,
        single: windows[0],
    }
}

#[test]
fn differential_generated_streams() {
    let mut seed = 1234567u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed >> 32
    };
    for case in 0..24 {
        let mut rows = Vec::new();
        let mut engine = preset().engine().unwrap();
        for i in 0..1000 {
            if i > 500 && next() % 100 == 0 {
                rows.clear();
                engine = preset().engine().unwrap();
            }
            let total = if i % 300 < 35 { 0 } else { next() % 20_000 };
            let errors = total * (next() % (40 + 15 * case)) / 10_000;
            let c = Counts { total, errors };
            rows.push(c);
            assert_eq!(engine.push(c), reference(&rows), "case {case}, minute {i}");
        }
    }
}
