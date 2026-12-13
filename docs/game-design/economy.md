# Living economy — Section 11

Residents in Nahrabad earn wages, buy food, use household pantries and pay for housing
and utilities. Firms compete for labor and purchases, lease premises separately from
ownership, and can fail. The seeded district includes the ten operators from the
[world bible](../world-bible/economy-history.md); the founding command supports all
twelve business categories. District assignments and ownership forms are seed data.

## Authority, interfaces and scheduling

`simulation/src/economy` is a standalone crate in the economy workstream's owned directory.
It mirrors the economic subset of the [v1 engine contract](../contracts/engine-contracts.md)
for numeric typed IDs, integer paisa, hourly ticks, tagged commands and append-only
events. `EconomyWorld` owns state in this runner. Use `apply_command` for authenticated
mutations, snapshots for clients, and the raw ledger/events only on the server.
The host must route non-economic commands and filter factual events by its knowledge
system before exposing them. Presence, delegation and controller matching restrict what
AI or players can do. Loans, savings, system tax policy and explicit player `WorkHour`
are local economy commands; this does not change the shared v1 schemas. Resident setup
and scenario controls are system-only. The standalone crate exposes a canonical
FNV-1a hash of its serialized state, including the seeded ChaCha8 RNG.

### Live foundation World

The foundation runner uses its own authoritative ledger and existing daily, weekly,
and monthly hooks. The standalone crate remains a separate test harness; the two
runners do not share state or save formats.

- **Municipality:** A monthly deficit or a low reserve moves income tax up by one
  percentage point, within the existing 5–25% band. A sustained surplus above the
  reserve band can lower the rate. Extra public-works posts use a share of recent
  net revenue, with a larger share during high unemployment. At the tax floor,
  a portion of surplus above eight months of operating spending goes back to
  households as a per-person income-tax rebate rather than accumulating indefinitely.
- **Food shortages:** Low pantry coverage is addressed by imports for eligible
  empty pantries when farm productivity, seller capacity or grocer stock is low.
  The Municipality pays External through the ledger, with a daily spending cap.
  Where farms or grocers are scarce, a budgeted matching grant lowers the cost
  of entry; grocery prices during shortages account for replacement import costs.
- **Recession:** Weak sales and payroll stress lower AI-managed private wages
  in bounded steps. Businesses reopen vacancies when demand and cash can support
  them; weak export markets allow workshop prices to adjust toward domestic demand.
  Benefits and discretionary spending are bounded by available reserves.
- **Insolvent closure:** Cash on hand goes to final wages before owner liquidation.
  Employees share that cash in proportion to earned wages, with rounding in integer
  paisa and citizen ID order making the remainder deterministic.

| Cadence | Economy work |
| --- | --- |
| Hourly | Work accrues at the rate in effect for each hour, 08:00–15:00 Monday–Saturday. AI/offline delegates shop and eat at 18:00; online players use commands. |
| Daily | Record hunger, buy inventory, settle external sales and let AI managers select applicants. |
| Weekly | Settle payroll and unemployment benefits; react to excess stock and unfilled demand with bounded basis-point price and wage changes. |
| Monthly | Collect household rent and utility bills; service loans and savings claims; close business cash-flow statements, collect tax on positive operating cash flow and check insolvency. |

A resident needs a meal a day. Water and other utilities are an aggregate bill. Housing,
liquidity and recent simulation-wide nourishment history for each household determine
its 0–100 living index. Two consecutive short rent payments release the home but do
not cancel arrears. Commercial premises are returned after recurring insolvency;
outstanding payroll, lease, tax and bank obligations remain. Members can own their
home even though a shop they manage is rented.

## Cash and liabilities

All cash movements post a positive, validated amount between distinct known accounts.
Every paisa credited has a matching debit in the same transaction; no domestic account
can go negative. Failed arithmetic, insufficient cash and repeated idempotency keys
leave ledger balances and the append-only journal unchanged. Balances sum to zero.

| Flow | Effect on settlement money |
| --- | --- |
| Opening funds, outside sales, explicit authorized municipal imports | Enter from External (account 0) |
| Imported supplies and utility bills | Exit to External |
| Wages, grocery purchases, business capital, gifts, rent, tax and benefits | Recirculate; the Municipality is account 1 |
| Savings deposits, withdrawals, loan disbursements and loan collections | Recirculate through Veltic Mutual Bank (account 2) |

Net money supply is the negated External balance. GDP is nominal cumulative final
sales (local groceries and outside sales); it excludes intermediate stocking costs
and financial transfers. CPI tracks the lowest offered grocery unit price against
the seeded basket price. When no grocery seller operates it carries forward the
last reading. Monthly inflation compares month-end CPI values. A shortage is an
unfilled stock request rather than a customer's inability to afford an item.
Shocks affect trade demand and available restocking stock; the runner does not model
a full supply chain or assume cash imports cause immediate inflation.

Savings are claims on pooled bank cash and accrue monthly at a nominal 2% annual
rate, rounded down in paisa. Loans require liquidity and integer credit underwriting;
eligible property or business equipment can secure a single outstanding loan at a
time. Monthly collection pays interest first, and three consecutive missed
installments exclude the loan from bank solvency assets. If cash and performing loans
cannot cover claims, or cash falls below the liquidity floor, the Reserve House blocks
new deposits, withdrawals and lending. The monthly settlement distributes available
cash pro rata toward claims; unpaid balances and collateral records remain. There is
no automatic foreclosure, bailout or off-ledger currency issuance.

The headless tests cover rejection atomicity, replay, determinism and eight stress
scenarios. The annual 8,640-hour run checks invariants every hour and replays the
cash journal at year end.
