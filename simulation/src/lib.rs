//! SOCIETY headless society engine.
//!
//! The engine owns authoritative society state (citizens, households, businesses,
//! money, relationships, events) and advances it in hourly ticks without any
//! renderer. Clients (Unreal, backend services, AI orchestration) read state through
//! views and the event log, and change it only through validated [`commands::Command`]s.

pub mod autonomy;
pub mod citizens;
pub mod commands;
pub mod config;
pub mod economy;
pub mod generator;
pub mod ids;
pub mod institutions;
pub mod invariants;
pub mod metrics;
pub mod names;
pub mod narratives;
pub mod persistence;
pub mod relationships;
pub mod time;
pub mod views;
pub mod world;

pub use config::SimConfig;
pub use world::World;

/// Money in paisa (1/100 of a sikka, the fictional currency). Integer to keep the ledger exact.
pub type Money = i64;
pub const PAISA_PER_SIKKA: Money = 100;
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn sikka(amount: i64) -> Money {
    amount * PAISA_PER_SIKKA
}

pub fn format_money(m: Money) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let a = m.unsigned_abs();
    format!("{sign}{}.{:02} SKA", a / 100, a % 100)
}
