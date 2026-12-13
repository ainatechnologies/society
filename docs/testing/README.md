# Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release -p society-sim-cli -- soak --seed 1 --citizens 1000 --days 3600 --csv out/metrics.csv
```

Test suites (`simulation/tests/`): determinism and persistence (same seed → same hash; restore-then-continue
equals a continuous run; tampered, foreign and future-version saves rejected), commands (authorisation,
rejected commands leave state untouched, founding/hiring/lay-off, online vs offline players), stability
(6 months with invariants each month; every scenario for 150 days).

`soak` checks invariants every 30 days and round-trips a save at the end; it exits non-zero on any violation.

## Observed results (engine PR, 1.100.0 toolchain, 4-vCPU Linux VM, release build)

| Run | Days | Final pop | Employed | Unemp. | Businesses | Hungry (day) | Invariant violations | Speed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| baseline seed 1, 1,000 citizens | 3,600 | 1,000 | 650 | 0.0% | 62 | 49 | 0 | 4,342 ticks/s |
| recession seed 2 | 720 | 1,000 | 339 | 41.7% | 46 | 197 | 0 | 5,537 ticks/s |
| shortage seed 2 | 720 | 1,000 | 124 | 79.7% | 44 | 3,036 | 0 | 4,430 ticks/s |
| cash-flood seed 2 | 720 | 1,000 | 563 | 0.0% | 58 | 84 | 0 | 5,286 ticks/s |
| low-population seed 2, 60 citizens | 720 | 60 | 31 | 8.8% | 8 | 0 | 0 | 144,377 ticks/s |
| baseline seed 3, 5,000 citizens | 360 | 5,000 | 2,640 | 6.4% | 173 | 335 | 0 | 793 ticks/s (4.0M citizen-hours/s) |

Every run's final save round-tripped to an identical state hash. 10-year save: 16.9 MB.

Findings for the economy and citizens workstreams:
- Baseline money in the settlement grows for about 3 years then plateaus (23.6M SKA year 1, 41.9M year 10).
  The municipal reserve falls from 3.7M (year 1) to 1.5M (year 10) with tax at its 5% floor: public works and
  pensions outspend revenue, so the treasury would run dry in a longer run.
- Recession lifts unemployment to about 42% and income tax to 15%.
- Shortage (farm productivity cut) collapses the settlement: 80% unemployment, an empty treasury and widespread
  hunger. No recovery mechanism (food aid, price controls, farm re-entry) exists yet.
- Hunger is concentrated in single-person elderly households and children overnight.
- Population is fixed: no births, deaths or migration yet.
