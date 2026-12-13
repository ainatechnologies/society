//! Shared world calendar. One tick is one in-world hour. The calendar is deliberately
//! regular (30-day months, 360-day years, 7-day weeks with a 6-day working week) so
//! every system can reason about periods without leap rules.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const HOURS_PER_DAY: u64 = 24;
pub const DAYS_PER_WEEK: u64 = 7;
pub const DAYS_PER_MONTH: u64 = 30;
pub const MONTHS_PER_YEAR: u64 = 12;
pub const DAYS_PER_YEAR: u64 = DAYS_PER_MONTH * MONTHS_PER_YEAR;

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct Tick(pub u64);

impl Tick {
    pub fn from_day_hour(day: u64, hour: u64) -> Tick {
        Tick(day * HOURS_PER_DAY + hour)
    }
    pub fn hour(self) -> u32 {
        (self.0 % HOURS_PER_DAY) as u32
    }
    pub fn day_index(self) -> u64 {
        self.0 / HOURS_PER_DAY
    }
    /// 0 = Monday .. 6 = Sunday (rest day).
    pub fn weekday(self) -> u32 {
        (self.day_index() % DAYS_PER_WEEK) as u32
    }
    pub fn is_workday(self) -> bool {
        self.weekday() < 6
    }
    pub fn day_of_month(self) -> u32 {
        (self.day_index() % DAYS_PER_MONTH) as u32 + 1
    }
    pub fn month(self) -> u32 {
        ((self.day_index() / DAYS_PER_MONTH) % MONTHS_PER_YEAR) as u32 + 1
    }
    pub fn month_index(self) -> u64 {
        self.day_index() / DAYS_PER_MONTH
    }
    pub fn year(self) -> u64 {
        self.day_index() / DAYS_PER_YEAR + 1
    }
    pub fn days_since(self, earlier: Tick) -> u64 {
        self.day_index().saturating_sub(earlier.day_index())
    }
}

impl std::fmt::Display for Tick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Y{} M{:02} D{:02} {:02}:00",
            self.year(),
            self.month(),
            self.day_of_month(),
            self.hour()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_fields() {
        let t = Tick::from_day_hour(0, 0);
        assert_eq!(
            (t.year(), t.month(), t.day_of_month(), t.weekday()),
            (1, 1, 1, 0)
        );
        let t = Tick::from_day_hour(DAYS_PER_YEAR + 31, 14);
        assert_eq!(
            (t.year(), t.month(), t.day_of_month(), t.hour()),
            (2, 2, 2, 14)
        );
        assert!(!Tick::from_day_hour(6, 10).is_workday());
        assert_eq!(t.to_string(), "Y2 M02 D02 14:00");
    }
}
