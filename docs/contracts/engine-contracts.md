# Engine contracts (v1)

The interface between the headless society engine (`simulation/`) and every other workstream: Unreal client,
web prototype, backend services, AI orchestration and tools. Machine-readable JSON Schemas are generated into
`contracts/` by `society-sim schema --out contracts/`. Changing anything here needs an ADR and a version bump.

## 1. Authority

- The engine owns all persistent society state. Clients render **views** and send **commands**; the engine
  validates every command against current state and either applies it atomically or rejects it with an error.
- Generative AI never mutates state directly. An AI orchestrator may *propose* commands for AI citizens; they go
  through the same validation as player commands.
- Rendering, animation and physics are client concerns. The engine has no notion of meshes, frames or
  coordinates beyond abstract locations.

## 2. Identifiers

Typed, dense integer ids, never reused, stable across save/restore and referenced from event history.

| Type | Rust | JSON | Display |
| --- | --- | --- | --- |
| Citizen | `CitizenId(u32)` | number | `cit-12` |
| Household | `HouseholdId(u32)` | number | `hh-3` |
| Business / organisation | `BusinessId(u32)` | number | `biz-7` |
| Property | `PropertyId(u32)` | number | `prop-40` |
| Ledger account | `AccountId(u32)` | number | `acct-2` |
| Event | `EventId(u64)` | number | `evt-1001` |
| Transaction | `TxId(u64)` | number | `tx-55` |

Players are identified by an opaque `player_id: String` issued by `backend/identity`. A human-controlled citizen
carries `Controller::Human { player_id, online, delegation }`; AI citizens carry `Controller::Ai`. Both use the
same `Citizen` representation.

## 3. Money

- `Money = i64` in **paisa**; 100 paisa = 1 **sikka** (SKA), the currency of Daryastan. No floats.
- Double-entry ledger: every paisa lives in exactly one account. Account 0 is `External` (the economy outside the
  simulated settlement, the only account allowed below zero); account 1 is the `Municipality`.
- Invariant: the sum of all balances is always 0, so `-External.balance` is the net money that has entered.
- Every transfer is atomic, validated (positive amount, distinct known accounts, sufficient funds) and recorded
  with a `TxReason`.

## 4. Time

- One tick = one in-world hour. `Tick(u64)` counts hours since the world began.
- Regular calendar: 24-hour days, 7-day weeks (Mon–Sat working days, Sunday rest), 30-day months, 360-day years.
- Display: `Y1 M01 D01 08:00`.
- Engine cadence: hourly (autonomy, work, shopping, conversations), daily (restocking, trade, memory decay,
  ageing, metrics), weekly (payroll, benefits, staffing, prices, relationship drift), monthly (rent, business
  accounts and tax, municipal budget, labour participation, entrepreneurship).

## 5. Commands (client/service → engine)

`commands::apply(world, issuer, command) -> Result<Outcome, CommandError>`. JSON uses `{"type": "...", ...}`.

| Command | Issued by | Effect |
| --- | --- | --- |
| `CreateCharacter { player_id, given_name, family_name, sex, age_years, ambition }` | identity / character creation | New citizen + household, starting savings, bound to the player |
| `SetPresence { citizen, online }` | multiplayer | Online humans act only by command; offline humans follow their delegation |
| `SetDelegation { citizen, delegation }` | client | What the engine may do for an offline player (go to work, buy essentials) |
| `Move { citizen, location }` | client / multiplayer | Moves a citizen to a valid home, operating business, or the public square and wakes them if asleep |
| `WorkShift { citizen }` | client | Logs one work hour at the citizen's open employer (max once per tick, subject to weekly hours and energy limits) |
| `ApplyForJob { citizen, business }` | client / AI | Joins the applicant list; the owner (or the engine for AI owners) decides at day end |
| `QuitJob { citizen }` | client / AI | Leaves current job |
| `Hire { owner, business, applicant }` | client | Owner hires a citizen who applied |
| `LayOff { owner, business, employee }` | client | Owner dismisses an employee (consequences: trust, memories, events) |
| `SetWage { owner, business, hourly_wage }` / `SetPrice { owner, business, price }` | client | Owner business decisions |
| `FoundBusiness { citizen, kind, name }` | client / AI | Uses household savings as startup capital; needs vacant premises |
| `BuyGroceries { citizen }` / `EatMeal { citizen }` | client | Needs and household pantry |
| `Talk { citizen, target }` | client / AI | A conversation; shifts the relationship and may spread news |
| `GiveMoney { from, to, amount }` | client | Validated gift between households |

Issuers: `Issuer::Player { player_id }` may act only as citizens it controls; `Issuer::Ai` only for AI citizens;
`Issuer::System` for admin tools and tests.

## 6. Events (engine → everyone)

Append-only `WorldEvent { id, tick, kind, visibility, importance }`. `kind` is tagged JSON
(`{"type": "Hired", "citizen": 4, "business": 2}`). Kinds in v1: `Hired`, `LaidOff`, `Quit`, `BusinessFounded`,
`BusinessClosed`, `PayrollMissed`, `BecameFriends`, `Argument`, `StartedDating`, `BrokeUp`, `Married`, `MovedIn`,
`RentArrears`, `Evicted`, `WentHungry`, `ComingOfAge`, `TaxRateChanged`, `Gift`.

Knowledge is separate from fact: an event is known first-hand only by witnesses determined by `visibility`
(`Participants`, `Household`, `Workplace`, `Public`). Others learn it through conversation as `ToldBy(citizen)` or
`Rumour` memories. Clients must show a player only what their citizen knows.

## 7. Views (engine → clients)

Read-only, serialisable snapshots: `WorldSummary`, `CitizenView`, `HouseholdView`, `BusinessView`, `EventView`
(with chronicle text). Views never expose another citizen's private memories.

## 8. Save envelope (v4)

```json
{ "format": "society-save", "format_version": 4, "engine_version": "0.1.0",
  "tick": 8640, "state_hash": "fnv1a64 hex of the canonical world JSON", "world": { ... } }
```

Saves are written atomically (temp file + rename). Loading verifies the hash, runs format migrations and checks
world invariants. A restored world continues bit-identically to one that never stopped.

The engine reads v1, v2 and v3 saves after verifying their original world hash. Missing daily-life state,
population history and employment shift tracking get defaults; population dynamics remain off for pre-v3 saves.
The engine always writes v4. Older runners reject v4 rather than treating archived citizens as active or dropping
family history or shift state.

## 9. Determinism

Same seed + same command sequence at the same ticks ⇒ identical state hash. All randomness comes from the
world's seeded ChaCha8 RNG, which is part of the save.
