//! Authoritative double-entry ledger. Every unit of money lives in exactly one account.
//! The `External` account represents the economy outside the simulated settlement and
//! is the only account allowed to go negative, so `sum(balances) == 0` always holds and
//! `-external.balance` is exactly the net money that has entered the settlement.

use crate::ids::{AccountId, BusinessId, HouseholdId, TxId};
use crate::time::Tick;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const EXTERNAL: AccountId = AccountId(0);
pub const MUNICIPALITY: AccountId = AccountId(1);
const RECENT_TX_CAPACITY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AccountOwner {
    External,
    Municipality,
    Household(HouseholdId),
    Business(BusinessId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub owner: AccountOwner,
    pub balance: Money,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum TxReason {
    InitialEndowment,
    Wage,
    IncomeTax,
    Rent,
    FoodPurchase,
    MealPurchase,
    GoodsPurchase,
    Wholesale,
    Import,
    Export,
    RawMaterials,
    OwnerDraw,
    BusinessTax,
    StartupCapital,
    UnemploymentBenefit,
    NationalGrant,
    Liquidation,
    HouseholdMerge,
    Gift,
    ExternalGrant,
    Pension,
    LuxuryImport,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Transaction {
    pub id: TxId,
    pub tick: Tick,
    pub from: AccountId,
    pub to: AccountId,
    pub amount: Money,
    pub reason: TxReason,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct FlowStat {
    pub count: u64,
    pub total: Money,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LedgerError {
    NonPositiveAmount,
    SameAccount,
    UnknownAccount(AccountId),
    InsufficientFunds {
        account: AccountId,
        balance: Money,
        requested: Money,
    },
}

impl std::fmt::Display for LedgerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ledger {
    pub accounts: Vec<Account>,
    pub next_tx: u64,
    pub recent: VecDeque<Transaction>,
    pub flows: BTreeMap<TxReason, FlowStat>,
}

impl Default for Ledger {
    fn default() -> Self {
        Ledger::new()
    }
}

impl Ledger {
    pub fn new() -> Ledger {
        let mut l = Ledger {
            accounts: Vec::new(),
            next_tx: 0,
            recent: VecDeque::new(),
            flows: BTreeMap::new(),
        };
        l.open(AccountOwner::External);
        l.open(AccountOwner::Municipality);
        l
    }

    pub fn open(&mut self, owner: AccountOwner) -> AccountId {
        let id = AccountId(self.accounts.len() as u32);
        self.accounts.push(Account {
            id,
            owner,
            balance: 0,
        });
        id
    }

    pub fn balance(&self, a: AccountId) -> Money {
        self.accounts[a.idx()].balance
    }

    /// Atomic transfer: either both sides change or nothing does.
    pub fn transfer(
        &mut self,
        tick: Tick,
        from: AccountId,
        to: AccountId,
        amount: Money,
        reason: TxReason,
    ) -> Result<TxId, LedgerError> {
        if amount <= 0 {
            return Err(LedgerError::NonPositiveAmount);
        }
        if from == to {
            return Err(LedgerError::SameAccount);
        }
        for a in [from, to] {
            if a.idx() >= self.accounts.len() {
                return Err(LedgerError::UnknownAccount(a));
            }
        }
        let balance = self.accounts[from.idx()].balance;
        if from != EXTERNAL && balance < amount {
            return Err(LedgerError::InsufficientFunds {
                account: from,
                balance,
                requested: amount,
            });
        }
        self.accounts[from.idx()].balance -= amount;
        self.accounts[to.idx()].balance += amount;
        let id = TxId(self.next_tx);
        self.next_tx += 1;
        let f = self.flows.entry(reason).or_default();
        f.count += 1;
        f.total += amount;
        if self.recent.len() == RECENT_TX_CAPACITY {
            self.recent.pop_front();
        }
        self.recent.push_back(Transaction {
            id,
            tick,
            from,
            to,
            amount,
            reason,
        });
        Ok(id)
    }

    /// Transfers up to `amount`, limited by the payer's balance. Returns what moved.
    pub fn transfer_up_to(
        &mut self,
        tick: Tick,
        from: AccountId,
        to: AccountId,
        amount: Money,
        reason: TxReason,
    ) -> Money {
        let avail = if from == EXTERNAL {
            amount
        } else {
            self.balance(from).min(amount)
        };
        if avail > 0 && self.transfer(tick, from, to, avail, reason).is_ok() {
            avail
        } else {
            0
        }
    }

    pub fn total(&self) -> i128 {
        self.accounts.iter().map(|a| a.balance as i128).sum()
    }

    /// Net money that has entered the settlement from outside.
    pub fn net_external_inflow(&self) -> Money {
        -self.balance(EXTERNAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conserves_money_and_rejects_overdraft() {
        let mut l = Ledger::new();
        let a = l.open(AccountOwner::Household(HouseholdId(0)));
        let b = l.open(AccountOwner::Household(HouseholdId(1)));
        l.transfer(Tick(0), EXTERNAL, a, 1000, TxReason::InitialEndowment)
            .unwrap();
        l.transfer(Tick(0), a, b, 400, TxReason::Gift).unwrap();
        assert_eq!(
            l.transfer(Tick(0), b, a, 401, TxReason::Gift),
            Err(LedgerError::InsufficientFunds {
                account: b,
                balance: 400,
                requested: 401
            })
        );
        assert_eq!(
            l.transfer(Tick(0), a, b, 0, TxReason::Gift),
            Err(LedgerError::NonPositiveAmount)
        );
        assert_eq!(
            l.transfer(Tick(0), a, a, 1, TxReason::Gift),
            Err(LedgerError::SameAccount)
        );
        assert_eq!((l.balance(a), l.balance(b)), (600, 400));
        assert_eq!(l.total(), 0);
        assert_eq!(l.net_external_inflow(), 1000);
        assert_eq!(l.transfer_up_to(Tick(0), b, a, 10_000, TxReason::Gift), 400);
        assert_eq!(l.flows[&TxReason::Gift].count, 2);
    }
}
