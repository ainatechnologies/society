use crate::time::Tick;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RoutinePhase {
    #[default]
    Sleep,
    Meal,
    CommuteToWork,
    Work,
    CommuteHome,
    Leisure,
}

impl RoutinePhase {
    pub(crate) fn at(tick: Tick, shift: Option<(u32, u32)>) -> Self {
        let hour = tick.hour();
        if !(6..23).contains(&hour) {
            return Self::Sleep;
        }
        if let Some((start, end)) = shift {
            if (start..end).contains(&hour) {
                return Self::Work;
            }
            if hour + 1 == start {
                return Self::CommuteToWork;
            }
            if hour == end {
                return Self::CommuteHome;
            }
        }
        match hour {
            7 | 12 | 18 => Self::Meal,
            _ => Self::Leisure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RoutinePhase;
    use super::RoutinePhase::*;
    use crate::time::Tick;

    #[test]
    fn schedules_a_shift_and_leaves_time_for_needs() {
        for (hour, expected) in [
            (0, Sleep),
            (7, Meal),
            (8, CommuteToWork),
            (9, Work),
            (12, Work),
            (16, Work),
            (17, CommuteHome),
            (18, Meal),
            (19, Leisure),
            (23, Sleep),
        ] {
            assert_eq!(RoutinePhase::at(Tick(hour), Some((9, 17))), expected);
        }
    }

    #[test]
    fn employer_hours_and_rest_days_control_commutes() {
        assert_eq!(RoutinePhase::at(Tick(34), Some((11, 20))), CommuteToWork);
        assert_eq!(RoutinePhase::at(Tick(35), Some((11, 20))), Work);
        assert_eq!(RoutinePhase::at(Tick(6 * 24 + 10), None), Leisure);
    }
}
