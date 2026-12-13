//! `society-sim`: headless runner for the SOCIETY engine.

use clap::{Parser, Subcommand};
use society_sim::citizens::population;
use society_sim::time::DAYS_PER_YEAR;
use society_sim::{
    config, invariants, metrics::DailySample, narratives::chronicle, persistence, views, SimConfig,
    World,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "society-sim",
    version,
    about = "Headless SOCIETY simulation runner"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate a new world and save it.
    New {
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 500)]
        citizens: u32,
        #[arg(long, default_value = "baseline")]
        scenario: String,
        #[arg(long)]
        no_population_dynamics: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Advance a saved world and save it again.
    Run {
        #[arg(long)]
        world: PathBuf,
        #[arg(long)]
        days: u64,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Print a summary of a saved world (JSON).
    Inspect {
        #[arg(long)]
        world: PathBuf,
        #[arg(long)]
        citizen: Option<u32>,
        #[arg(long)]
        business: Option<u32>,
    },
    /// Check invariants of a saved world.
    Verify {
        #[arg(long)]
        world: PathBuf,
    },
    /// Print notable events of a saved world.
    Chronicle {
        #[arg(long)]
        world: PathBuf,
        #[arg(long, default_value_t = 0.6)]
        min_importance: f64,
        #[arg(long, default_value_t = 40)]
        limit: usize,
    },
    /// Generate and run a world for N days, checking invariants each month; prints a
    /// monthly table and a final report. Exits non-zero on any violation.
    Soak {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value_t = 1000)]
        citizens: u32,
        #[arg(long, default_value_t = 360)]
        days: u64,
        #[arg(long, default_value = "baseline")]
        scenario: String,
        #[arg(long)]
        no_population_dynamics: bool,
        /// Write a save at the end.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Write daily metrics as CSV.
        #[arg(long)]
        csv: Option<PathBuf>,
    },
    /// Export JSON Schemas for commands, events, views and config.
    Schema {
        #[arg(long)]
        out: PathBuf,
    },
}

fn scenario_config(name: &str, seed: u64, citizens: u32) -> SimConfig {
    config::scenario(name, seed, citizens).unwrap_or_else(|| {
        eprintln!(
            "unknown scenario {name:?}; choose one of {:?}",
            config::SCENARIOS
        );
        std::process::exit(2)
    })
}

fn load(p: &Path) -> World {
    persistence::load(p).unwrap_or_else(|e| {
        eprintln!("failed to load {}: {e}", p.display());
        std::process::exit(1)
    })
}

fn save(w: &World, p: &Path) {
    persistence::save(w, p).unwrap_or_else(|e| {
        eprintln!("failed to save {}: {e}", p.display());
        std::process::exit(1)
    })
}

fn sika(m: i64) -> String {
    format!("{:.0}", m as f64 / 100.0)
}

fn row(s: &DailySample) -> String {
    format!(
        "{:>5} {:>5} {:>5} {:>6.1}% {:>4} {:>10} {:>10} {:>5.2} {:>11} {:>3}% {:>6} {:>6} {:>6} {:>5} {:>5} {:>6.2}",
        s.day,
        s.population,
        s.employed,
        s.unemployment_rate * 100.0,
        s.businesses_operating,
        sika(s.median_household_cash),
        sika(s.money_in_settlement),
        s.household_cash_gini,
        sika(s.municipality_balance),
        s.income_tax_percent,
        s.food_imported + s.food_bought_direct,
        s.food_exported,
        s.hungry_citizens,
        s.friendships,
        s.couples_married,
        s.avg_mood
    )
}

const HEADER: &str = "  day   pop   emp  unemp  biz  med_cash   money_in  gini   municipal tax f_imp  f_exp hungry frnds marrd   mood";

fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::New {
            seed,
            citizens,
            scenario,
            no_population_dynamics,
            out,
        } => {
            let mut cfg = scenario_config(&scenario, seed, citizens);
            cfg.population_dynamics = !no_population_dynamics;
            let w = society_sim::generator::generate(cfg);
            save(&w, &out);
            println!(
                "{}",
                serde_json::to_string_pretty(&views::summary(&w)).unwrap()
            );
        }
        Cmd::Run { world, days, out } => {
            let mut w = load(&world);
            let start = Instant::now();
            w.run_days(days);
            let secs = start.elapsed().as_secs_f64();
            save(&w, out.as_ref().unwrap_or(&world));
            eprintln!("advanced {days} days in {secs:.2}s");
            println!(
                "{}",
                serde_json::to_string_pretty(&views::summary(&w)).unwrap()
            );
        }
        Cmd::Inspect {
            world,
            citizen,
            business,
        } => {
            let w = load(&world);
            let json = match (citizen, business) {
                (Some(c), _) => serde_json::to_string_pretty(&views::citizen(
                    &w,
                    society_sim::ids::CitizenId(c),
                    true,
                ))
                .unwrap(),
                (_, Some(b)) => serde_json::to_string_pretty(&views::business(
                    &w,
                    society_sim::ids::BusinessId(b),
                ))
                .unwrap(),
                _ => serde_json::to_string_pretty(&views::summary(&w)).unwrap(),
            };
            println!("{json}");
        }
        Cmd::Verify { world } => {
            let w = load(&world);
            let v = invariants::check(&w);
            if v.is_empty() {
                println!(
                    "OK: {} citizens, {} events, tick {}, hash {}",
                    w.citizens.len(),
                    w.events.len(),
                    w.tick.0,
                    persistence::state_hash(&w)
                );
            } else {
                for x in &v {
                    println!("VIOLATION: {x}");
                }
                std::process::exit(1);
            }
        }
        Cmd::Chronicle {
            world,
            min_importance,
            limit,
        } => {
            let w = load(&world);
            for line in chronicle::notable(&w, min_importance, limit) {
                println!("{line}");
            }
        }
        Cmd::Soak {
            seed,
            citizens,
            days,
            scenario,
            no_population_dynamics,
            out,
            csv,
        } => {
            let mut cfg = scenario_config(&scenario, seed, citizens);
            cfg.population_dynamics = !no_population_dynamics;
            let gen_start = Instant::now();
            let mut w = society_sim::generator::generate(cfg);
            println!(
                "scenario={scenario} seed={seed} citizens={} generated in {:.2}s",
                w.citizens.len(),
                gen_start.elapsed().as_secs_f64()
            );
            println!("{HEADER}");
            let start = Instant::now();
            let mut violations = 0usize;
            let mut period_start = 0;
            if w.config.population_dynamics {
                println!("Age pyramid bands: 0-17, 18-34, 35-49, 50-64, 65+");
            }
            for day in 1..=days {
                w.run_days(1);
                if day % 30 == 0 || day == days {
                    let v = invariants::check(&w);
                    for x in &v {
                        println!("VIOLATION day {day}: {x}");
                    }
                    violations += v.len();
                    println!("{}", row(w.metrics.daily.last().unwrap()));
                }
                if w.config.population_dynamics && (day % DAYS_PER_YEAR == 0 || day == days) {
                    let report = population::report(&w, period_start);
                    let net = i64::from(report.immigrants) - i64::from(report.emigrants);
                    println!(
                        "Population through day {day}: {} | births={} deaths={} immigration={} emigration={} net={net:+} | age pyramid={:?}",
                        w.population(), report.births, report.deaths, report.immigrants, report.emigrants, report.age_pyramid
                    );
                    period_start = day;
                }
            }
            let secs = start.elapsed().as_secs_f64();
            let hours = days * 24;
            println!();
            let citizen_hours = w
                .metrics
                .daily
                .iter()
                .map(|sample| u64::from(sample.population) * 24)
                .sum::<u64>();
            println!("simulated {days} days ({hours} ticks) in {secs:.2}s = {:.0} ticks/s, {:.0} citizen-hours/s", hours as f64 / secs, citizen_hours as f64 / secs);
            println!(
                "events: {} total; by kind: {:?}",
                w.events.len(),
                w.events.counts
            );
            println!(
                "bonds: {}; ledger transactions: {}",
                w.social.len(),
                w.ledger.next_tx
            );
            let save_start = Instant::now();
            let data = persistence::save_string(&w).unwrap();
            let restored = persistence::load_str(&data).expect("restore");
            println!(
                "save/restore: {:.1} MB in {:.2}s, hash {} -> {} ({})",
                data.len() as f64 / 1e6,
                save_start.elapsed().as_secs_f64(),
                persistence::state_hash(&w),
                persistence::state_hash(&restored),
                if persistence::state_hash(&w) == persistence::state_hash(&restored) {
                    "identical"
                } else {
                    "MISMATCH"
                }
            );
            println!("invariant violations: {violations}");
            println!("chronicle sample:");
            for line in chronicle::notable(&w, 0.8, 12) {
                println!("  {line}");
            }
            if let Some(p) = csv {
                let mut wtr = String::new();
                let rows: Vec<serde_json::Value> = w
                    .metrics
                    .daily
                    .iter()
                    .map(|s| serde_json::to_value(s).unwrap())
                    .collect();
                if let Some(serde_json::Value::Object(first)) = rows.first() {
                    wtr.push_str(&first.keys().cloned().collect::<Vec<_>>().join(","));
                    wtr.push('\n');
                    for r in &rows {
                        if let serde_json::Value::Object(m) = r {
                            wtr.push_str(
                                &m.values()
                                    .map(|v| v.to_string())
                                    .collect::<Vec<_>>()
                                    .join(","),
                            );
                            wtr.push('\n');
                        }
                    }
                }
                if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir).unwrap();
                }
                std::fs::write(&p, wtr).unwrap();
            }
            if let Some(p) = out {
                save(&w, &p);
            }
            if violations > 0 {
                std::process::exit(1);
            }
        }
        Cmd::Schema { out } => {
            std::fs::create_dir_all(&out).unwrap();
            let schemas = [
                (
                    "command.schema.json",
                    schemars::schema_for!(society_sim::commands::Command),
                ),
                (
                    "issuer.schema.json",
                    schemars::schema_for!(society_sim::commands::Issuer),
                ),
                (
                    "outcome.schema.json",
                    schemars::schema_for!(society_sim::commands::Outcome),
                ),
                (
                    "command-error.schema.json",
                    schemars::schema_for!(society_sim::commands::CommandError),
                ),
                (
                    "event.schema.json",
                    schemars::schema_for!(society_sim::narratives::events::WorldEvent),
                ),
                (
                    "event-view.schema.json",
                    schemars::schema_for!(views::EventView),
                ),
                (
                    "world-summary.schema.json",
                    schemars::schema_for!(views::WorldSummary),
                ),
                (
                    "citizen-view.schema.json",
                    schemars::schema_for!(views::CitizenView),
                ),
                (
                    "business-view.schema.json",
                    schemars::schema_for!(views::BusinessView),
                ),
                (
                    "household-view.schema.json",
                    schemars::schema_for!(views::HouseholdView),
                ),
                ("sim-config.schema.json", schemars::schema_for!(SimConfig)),
                (
                    "daily-metrics.schema.json",
                    schemars::schema_for!(DailySample),
                ),
            ];
            for (name, schema) in schemas {
                std::fs::write(
                    out.join(name),
                    serde_json::to_string_pretty(&schema).unwrap() + "\n",
                )
                .unwrap();
                println!("wrote {}", out.join(name).display());
            }
        }
    }
}
