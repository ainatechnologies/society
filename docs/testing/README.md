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
| baseline seed 1, 1,000 citizens | 3,600 | 1,000 | 638 | 2.1% | 41 | 119 | 0 | 4,399 ticks/s |
| recession seed 2 | 720 | 1,000 | 246 | 58.6% | 32 | 222 | 0 | 5,449 ticks/s |
| shortage seed 2 | 720 | 1,000 | 78 | 87.4% | 11 | 4,769 | 0 | 4,637 ticks/s |
| cash-flood seed 2 | 720 | 1,000 | 556 | 0.0% | 36 | 70 | 0 | 5,076 ticks/s |
| low-population seed 2, 60 citizens | 720 | 60 | 35 | 0.0% | 8 | 0 | 0 | 138,007 ticks/s |
| baseline seed 3, 5,000 citizens | 360 | 5,000 | 2,654 | 6.2% | 155 | 185 | 0 | 745 ticks/s (3.7M citizen-hours/s) |

Every run's final save round-tripped to an identical state hash. 10-year save: 16.4 MB.

Findings for the economy and citizens workstreams:
- Baseline money in the settlement grows fast for 3 years then plateaus (21.9M SKA year 1 → 42.5M year 10).
  The municipal reserve peaks at 5.6M (year 3) then falls each year to 3.2M at year 10 with tax at its 5% floor.
- Recession drains the municipal treasury to 0 by year 2 with tax at its 25% cap.
- Shortage (farm productivity cut) collapses the settlement: 87% unemployment and widespread hunger. No
  recovery mechanism (food aid, price controls, farm re-entry) exists yet.
- Hunger is concentrated in single-person elderly households and children overnight.
- Population is fixed: no births, deaths or migration yet.
