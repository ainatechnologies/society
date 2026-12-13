# Milestones and acceptance criteria

Each phase closes only on observed evidence (test output, soak logs, builds, recordings), linked from the PR.

## Phase 0 — Foundation
- [x] Repository layout, `AGENTS.md` ownership map, `DEVELOPMENT.md`, `ROADMAP.md`.
- [x] Engine contracts v1 (`docs/contracts/engine-contracts.md`) and generated JSON Schemas (`contracts/`).
- [x] ADRs for engine choice and money/time/id representation.
- [x] CI: fmt, clippy `-D warnings`, tests, 1-year soak, schema drift check.
- [x] Risk register (`risk-register.md`).

## Phase 1 — Headless society
- [x] Citizens with personality, ambition, skills, education, needs, mood, memory.
- [x] Households with homes, pantry, savings, rent, eviction.
- [x] Jobs: applications, hiring, payroll with tax, layoffs, quitting, public staffing.
- [x] Businesses: farms, grocers, cafes, workshops, municipal office, school; founding and closure.
- [x] Double-entry ledger in integer paisa; external economy account.
- [x] Relationships: family, spouse, partner, friend, coworker, employer, rival; dating and marriage.
- [x] Event history plus per-citizen knowledge (witnessed, told, rumour).
- [x] Save/restore with hash verification; restore-then-continue is bit-identical.
- [x] Seeded determinism.
- [x] Command layer with issuer authorisation (player / AI / system).
- [x] 10-year soak at 1,000 citizens with zero invariant violations (see `docs/testing/README.md`).
- [ ] Economy calibration: money supply and municipal reserve still grow every year (see testing notes). Owner: economy.
- [ ] Ageing beyond coming-of-age/retirement: births and deaths. Owner: citizens.

## Phase 2 — Unreal foundation (owner: Unreal)
Project builds on a GPU host, third-person movement and camera, interaction prompt, engine bridge reading
`views` JSON and sending `commands`, one greybox block of Purana Pul. Evidence: build log, launch recording.

## Phase 3 — First playable slice
Create a character (`CreateCharacter`), take a job, pay rent, form one relationship, see a consequence in the
chronicle. Evidence: recorded playthrough on the target build.

## Phase 4 — Multiplayer foundation
Identity, persistence service using the save envelope, authoritative host applying commands, presence via
`SetPresence`, offline delegation, chat with moderation. Evidence: two-client test recording.
