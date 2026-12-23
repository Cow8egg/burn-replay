# burn-replay

Would a second window save an on-call engineer from a one-minute spike?
In this synthetic day both rules paged on the spike. The dual rule cleared it
22 minutes sooner and caught a later outage two minutes earlier.

| Synthetic event (UTC) | Dual rule, opened → resolved | One-hour rule, opened → resolved |
| --- | --- | --- |
| 06:00–06:01 spike | 06:01 → 06:06 | 06:01 → 06:28 |
| 08:00–08:30 outage | 08:06 → 08:59 | 08:08 → 09:21 |
| 12:00–18:00 degradation | 12:23 → 14:19 and 16:31 → 18:08 | No page |

**Four pages versus two.** Traffic climbs from 2,000 to 10,000 requests per
minute. The six-hour window still contains the morning outage when degradation
starts. As that outage ages out, the rule clears and eventually fires again.
The first page during a label counts for delay, measured from the event start
to the completed minute that opened it. This measures timing, not causation.

[Download the offline timeline](evidence/timeline.html) · [Inspect JSON](evidence/demo.json) · [Input day](fixtures/demo.csv)

## Run locally

Use Rust and Cargo 1.100.1 with a native linker. The first build fetches
locked crates. Subsequent runs can add Cargo’s `--offline` flag.

```sh
cargo run --locked -- demo
cargo test --locked
cargo clean
```

Expect JSON with one service named `checkout`. Its `dual.labels` delays are
1, 6 and 23 minutes. The single rule reports 1, 8 and null. Tests compare
every published report byte for byte and check 24,000 generated evaluations
against an [independent rescan](src/engine/tests.rs).

## Repeat the missing-minute drill

```sh
cargo run --locked -- replay fixtures/gap.csv
cargo run --locked -- replay fixtures/zero.csv fixtures/policy.json
```

The only change is the addition of `1,checkout,2026-01-01T01:01Z,0,0`.
Both pages open at 01:00. At 01:30 the [gap](evidence/gap.json) still leaves
both decisions unknown and both pages open. With the [observed idle minute](evidence/zero.json),
the single page resolves at 01:18 and the dual page at 01:22.

## How to read the rules

```text
CSV → ordered streams by service → four rolling sums per service
                                 → two independent incident histories → JSON or HTML
```

The [30-day example](fixtures/policy.json) uses the paging thresholds in the
[Google SRE Workbook](https://sre.google/workbook/alerting-on-slos/).
A 99.9% objective allows 0.001 errors per request. Each window compares
`sum(failed) / sum(total) / 0.001` to its threshold using checked integer
products. Averaging minute percentages would give 50% errors for a failed
single request followed by 999 successes. The correct rate is 0.1%, or 1× burn.

* Dual fires when both 60 and 5 minutes exceed 14.4×, or both 360 and 30
  minutes exceed 6×. Single uses just the fast long window. Equality is quiet.
* Gaps, incomplete history and entire windows without traffic give unknown.
  Either known quiet member makes a pair quiet. A firing pair wins even if
  the other is unknown. Both pairs must be quiet to report quiet.
* Firing opens one page. Unknown preserves it. Only quiet closes it. A later
  firing opens a new page without a cooldown. No resolution is inferred at EOF.
  Runs include both ends. Each service spans only its first to last bucket.
* At low volume one failure can dominate both windows. The tool has no
  minimum-volume filter and cannot infer whether missing data means an outage.

See the [operator guide](OPERATIONS.md) for CSV limits, custom policies,
HTML output, container and Kubernetes commands, data handling and troubleshooting.

[GitHub Actions, GitLab CI and local security checks](CI.md)
