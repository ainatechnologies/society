# ADR 0005: Online player Move/WorkShift commands, save format v4, and atomic purchase rejections

Status: accepted

## Context

Hosting the real `society-sim` engine in `backend/multiplayer` (#20) surfaced three engine gaps for connected human players:

1. Online human citizens are skipped by hourly autonomy and start at home (`Location::Home`) without any command to change location, preventing players who meet on the map from using `Command::Talk`.
2. Online human citizens who are hired have no way to log work hours and earn wages while staying connected, since hourly autonomy intentionally does not pull online players to work.
3. Rejected `Command::BuyGroceries` and `Command::EatMeal` calls mutated `turned_away_week`, `served_hour`, `served_this_hour`, and `today.grocery_trips` before returning `CommandError::Unavailable`, breaking command atomicity.

## Decision

1. Add `Command::Move { citizen, location }` to move a citizen to a valid non-dissolved `Location::Home`, an operating `Location::Business`, or `Location::Square`, waking them from `Activity::Sleeping` (and clearing `Activity::Working` when leaving a workplace). Freshly created online characters also start awake (`Activity::Leisure`).
2. Add `Command::WorkShift { citizen }` to log one hour of work at the citizen's open employer, subject to the same weekly hour cap (`54`) as autonomy and limited to at most once per tick via citizen-level `CitizenStats::last_worked`. `WorkShift` does not hard-block on `needs.energy` because connected players have no rest/sleep command yet. Hourly autonomy restores `BusinessStats::on_shift` for any citizen who worked the current tick without double-logging hours if they go offline mid-hour.
3. Bump `persistence::FORMAT_VERSION` from `3` to `4` because `CitizenStats` adds persisted `last_worked: Option<(Tick, BusinessId)>` and `BusinessStats` adds `on_shift_hour: u64`. Version 4 readers continue to accept version 1, 2, and 3 saves by verifying the stored hash and defaulting absent fields; the next write upgrades the envelope.
4. Make `market::buy_food` and `market::buy_meal` atomic on failure: check affordability and counter capacity before mutating any demand or trip counters, committing `turned_away_week` only when another seller serves the purchase.
