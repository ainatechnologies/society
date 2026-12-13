# ADR 0002: integer money, hourly ticks, dense typed ids

Status: accepted (Phase 0)

- Money is `i64` paisa in a double-entry ledger with an `External` account, making conservation checkable.
- One tick is one in-world hour on a regular calendar (30-day months, 360-day years) so every system can reason
  about periods without leap rules.
- Ids are dense typed integers that are never reused, so event history and saves never dangle.
