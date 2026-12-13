# World bible: Republic of Daryastan

Daryastan is a fictional South Asian republic. Its capital, **Nahrabad**, occupies a river crossing between a farm plain and a steep foothill belt. The capital runs on people who commute across those boundaries: a wholesaler opens before office workers board the bus; a repair apprentice can see the conference towers from the workshop but cannot afford to live near them.

- [Geography and districts](geography.md): physical relationships, services, occupants and land use.
- [Constitution and politics](institutions.md): offices, separation of powers, parties and safeguards.
- [Economy, history and stories](economy-history.md): employers, shared history and event entry points.
- [Art bible](../art-bible/README.md): visual standards for these same places and people.

## Scope and continuity

“Nahrabad” means the city proper in municipal documents and the wider capital region in everyday speech. Veyrak Ford is in that region but has its own council. Historical dates use **Charter Year** (CY); the baseline is **CY 48**, before any proposed world events resolve. CY is an editorial era, not a change to the engine's ticks or elapsed-year display. Milestones are setting history; the outcomes of live events are not. National geography establishes relationships, not map scale, streaming boundaries or an obligation to build it all at once.

**Purana Pul**, a close-knit neighborhood on Reedwall's market edge, is the first simulated settlement. The First Day opens there and runs to Ledger Rise by way of the crossing stop. Start with a home, a street, a café/market, and a usable route to a commercial workplace. Show a working daily routine and a consequential choice before expanding the explorable footprint. The remaining districts are canon, not a claim about current implementation.

## Handoff to simulation and content

Backticked `district_*`, `inst_*`, `party_*` and `co_*` keys identify setting entities across documents. Keep keys stable on display-name changes; do not infer authority, ownership or geography from key text. These are editorial content keys, not persistent engine IDs. World generation can bind a key to a generated typed ID (e.g. a firm to a `BusinessId`). Follow the [engine contracts](../contracts/engine-contracts.md): the engine owns persistent state, clients read views and request changes through validated commands. Example effects and schedules describe desired behavior, not implemented mechanics or fixed balance constants.

For each playable parcel, record its district, use, owner, operator/occupants, opening or occupancy schedule, and economic role (rent, employment, sales, rates, or a funded public service). Keep renter and owner separate. For each major public decision, record the proposing authority, approving authority, funding, effective time, affected places and observable results. Authors should be able to follow a decision from the public record to a route, household, workplace or service that changes.

## Originality and rights

The new characters, organizations, names and identity designs in this bible are fictional creations for SOCIETY, not portrayals or endorsements of real counterparts. Take cues from climate, street use, construction and civic life across multiple references; do not trace a real map, signature building, emblem or identifiable likeness, or use private information. Before public release, screen names and marks for confusing similarities in relevant markets, review language and cultural associations, and clear any third-party reference or asset for its intended use. Record source, creator, license and restrictions; omit material whose rights are unclear. Fictional intent is not trademark or legal clearance.
