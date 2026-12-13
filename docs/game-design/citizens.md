# Citizen routines and autonomy

## Population dynamics

The engine defaults to no demographic changes. Headless `new` and `soak` opt in unless
`--no-population-dynamics` is passed; `run` honors the save's setting. Human ages are
held fixed when dynamics are enabled, including while offline. AI ageing uses the shared
360-day calendar. Leave the setting off for persistent multiplayer.

- Married AI adults sharing a home can conceive if housing has room and their household
  can afford another member. After 270 days a newborn joins the household with a new
  citizen ID and both parent links, even if the other parent has since died.
- Monthly AI mortality depends on age, hunger and housing stress. Ambient citizens are
  sampled as cohorts by age and stress. Departures retain stable IDs for history but
  no longer participate in city life.
- Surviving household members retain their estate. Otherwise a death settles cash and
  titles to a living relative's household or the municipality. Businesses close via
  the economy's existing final-payroll and liquidation path. Orphan siblings move
  together to a suitable AI relative's household where possible; otherwise they keep
  their home and estate, with pantry purchases made on their behalf.
- Affordable vacant homes and job prospects attract incoming workers, who bring
  savings through the external ledger account. Long-term unemployed AI adults living
  alone may leave when the labor market and living costs are unfavorable. The same
  cheaper-family-home relocation used by autonomy gives them a local alternative.
  Headless housing uses Purana Pul, Nahr Kinara and Shahi Bagh address districts.

Run ten in-world years with:

```sh
cargo run --release -p society-sim-cli -- soak --seed 1 --citizens 1000 --days 3600
```

See [sample output](../../simulation/src/citizens/docs/population-soak.txt).

## Scope of daily autonomy

Sections 9.1–9.3 run inside the headless `society-sim` engine. There is no separate citizen world or random generator: hourly routines use the engine calendar and discretionary choices draw from the saved `World::rng`.

## State and fidelity

`Citizen` is shared by AI and human controllers. Identity, birthday, employment, education, skills, Big Five personality, ambition, needs, mood and recent event memories are citizen state. Household links resolve residence, cash, pantry and rent obligations through the existing property and ledger systems. Social bonds hold reputation and relationships; the event log holds consequential history. The decision policy uses ambitions and personality as preferences rather than storing a second copy of them. `DailyLife` stores the current routine phase, training hours, civic activity and opinions about events the citizen has learned about. These fields are part of engine saves, not public views of another citizen's private state.

| Tier | Discretionary decisions | Scope |
| --- | --- | --- |
| Ambient | One eligible hour in three | Core daily needs and basic economic participation |
| Persistent | One eligible hour in two | More job alternatives; training, friendships, civic activity and housing choices |
| Important | Every eligible hour | Broader search and reflection on significant experiences |
| Human | None | Player commands; offline delegation is limited to authorised essentials |

An AI citizen becomes Important while a proprietor, while connected to an online player through a household or close tie, or for up to 24 hours after learning about a significant event. When no relevance condition remains, the citizen returns to their normal tier. Mandatory routines and needs still run hourly.

## A day in Purana Pul

The schedule uses employers' opening hours, including the calendar's Sunday rest rules. Citizens sleep, commute, work, eat and take time off. Hunger and fatigue can override discretionary plans. Commutes are abstract: citizens pass through the public square on the way to a shift and return home afterward. During discretionary time the engine ranks available actions by utility, e.g. job wages and aptitude, stale friendships, curiosity, rent pressure, civic ambition, and known events. Seeded noise varies close decisions.

AI applications, standard purchases, meals and deliberate conversations use the same command validators as players. The existing economy handles household rent and arrears, entrepreneurship, employer hiring and payroll, inventory, and prices. Housing moves use the existing household transfer; a lone AI renter in arrears can join trusted AI relatives when there is spare capacity and a lower rent. Adult study builds skills rather than granting a degree; community activity uses the public square, not a separate event calendar. Opinions use only the citizen's own memories and do not generate dialogue or reveal events to other citizens.

From the repository root, run the headless sample with:

```sh
cargo test -p society-sim --lib autonomy::tests::nahrabad_day -- --exact --nocapture
```

The run uses seed 42, a generated population of about 1,000, and one online player. It traces three named workers across different shifts and prints day totals and a deterministic world hash. See the [sample day](../../simulation/src/citizens/docs/sample-day.txt).
