# Headless simulation (`simulation/`)

Crate `society-sim` (library) and `society-sim-cli` (binary `society-sim`).

## Module map

| Module | Purpose | Owner |
| --- | --- | --- |
| `world` | `World` state, tick loop, households, event recording | Core engine |
| `generator` | Procedural starting settlement (families, homes, savings, businesses, ties) | Core engine |
| `commands` | Validated, authorised commands — the only external write path | Core engine |
| `views` | Read-only JSON views (summary, citizen, business, household, events) | Core engine |
| `persistence` | Save envelope, state hash, atomic writes, migration | Core engine |
| `invariants` | Money, id, membership, employment, occupancy and range checks | Core engine |
| `metrics` | Daily samples (employment, cash, Gini, trade, hunger, mood, ties) | Core engine |
| `citizens` | Citizen model: personality, ambition, skills, needs, controller, fidelity | Citizens |
| `autonomy` | Hourly decisions, needs, work, shopping, ageing, partnerships, conversations | Citizens |
| `economy` | Ledger, labour market, businesses, markets, housing | Economy |
| `institutions` | Municipality: taxes, benefits, pensions, grants, tax policy | Economy |
| `relationships` | Directed social graph with ties and decay | Relationships |
| `narratives` | Events, per-citizen memory and gossip sources, chronicle text | Narrative |

## Tick order (one tick = one hour)

1. Hour 0: start of day — rent (1st of month), shocks, daily resets.
2. Every hour: `autonomy::hourly` — needs, work shifts and production, decisions, conversations.
3. Hour 23: end of day — markets close (restock, exports), hiring, daily autonomy (ageing, memory decay,
   partnerships), metrics sample; weekly payroll, benefits, pensions, prices, discretionary spending, staffing;
   monthly accounts, taxes, budget, labour participation, entrepreneurship.

## Human players

A human citizen (`Controller::Human`) is never moved by autonomy while online. Offline, it follows its
`OfflineDelegation` (attend work, buy essentials, socialise). AI orchestration may only command AI citizens.
