use crate::contracts::{AccountId, Money, Tick, TxId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const EXTERNAL: AccountId = AccountId(0);
pub const MUNICIPALITY: AccountId = AccountId(1);
pub const BANK: AccountId = AccountId(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TxReason {
    OpeningBalance,
    ExternalTrade,
    Restocking,
    GrocerySale,
    Payroll,
    Benefits,
    Rent,
    Utilities,
    BusinessCapital,
    Tax,
    Gift,
    Deposit,
    Withdrawal,
    LoanDisbursement,
    LoanRepayment,
    ReserveResolution,
    MunicipalTransfer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgerError {
    UnknownAccount,
    SameAccount,
    InvalidAmount,
    InsufficientFunds,
    DuplicateKey,
    Overflow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub id: TxId,
    pub tick: Tick,
    pub from: AccountId,
    pub to: AccountId,
    pub amount: Money,
    pub reason: TxReason,
    pub idempotency_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ledger {
    balances: Vec<Money>,
    journal: Vec<Transaction>,
    keys: BTreeMap<String, TxId>,
    entered: i128,
    left: i128,
}

impl Default for Ledger {
    fn default() -> Self {
        Self {
            balances: vec![0; 3],
            journal: Vec::new(),
            keys: BTreeMap::new(),
            entered: 0,
            left: 0,
        }
    }
}

impl Ledger {
    pub fn open_account(&mut self) -> Result<AccountId, LedgerError> {
        let id = AccountId(u32::try_from(self.balances.len()).map_err(|_| LedgerError::Overflow)?);
        self.balances.push(0);
        Ok(id)
    }

    pub fn balance(&self, account: AccountId) -> Option<Money> {
        self.balances.get(account.0 as usize).copied()
    }

    pub fn transactions(&self) -> &[Transaction] {
        &self.journal
    }

    pub fn external_flows(&self) -> (i128, i128) {
        (self.entered, self.left)
    }

    pub fn transfer(
        &mut self,
        tick: Tick,
        from: AccountId,
        to: AccountId,
        amount: Money,
        reason: TxReason,
        idempotency_key: Option<&str>,
    ) -> Result<TxId, LedgerError> {
        if idempotency_key.is_some_and(|key| self.keys.contains_key(key)) {
            return Err(LedgerError::DuplicateKey);
        }
        let (debit, credit) = self.post_balances(from, to, amount)?;
        let id = TxId(u64::try_from(self.journal.len()).map_err(|_| LedgerError::Overflow)?);
        self.balances[from.0 as usize] = debit;
        self.balances[to.0 as usize] = credit;
        if from == EXTERNAL {
            self.entered += i128::from(amount);
        } else if to == EXTERNAL {
            self.left += i128::from(amount);
        }
        if let Some(key) = idempotency_key {
            self.keys.insert(key.to_owned(), id);
        }
        self.journal.push(Transaction {
            id,
            tick,
            from,
            to,
            amount,
            reason,
            idempotency_key: idempotency_key.map(str::to_owned),
        });
        Ok(id)
    }

    pub(crate) fn post_balances(
        &self,
        from: AccountId,
        to: AccountId,
        amount: Money,
    ) -> Result<(Money, Money), LedgerError> {
        if amount <= 0 {
            return Err(LedgerError::InvalidAmount);
        }
        if from == to {
            return Err(LedgerError::SameAccount);
        }
        let source = self.balance(from).ok_or(LedgerError::UnknownAccount)?;
        let destination = self.balance(to).ok_or(LedgerError::UnknownAccount)?;
        if from != EXTERNAL && source < amount {
            return Err(LedgerError::InsufficientFunds);
        }
        let debit = source.checked_sub(amount).ok_or(LedgerError::Overflow)?;
        let credit = destination
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        Ok((debit, credit))
    }

    pub fn verify_invariants(&self) -> Result<(), &'static str> {
        if self.balances.iter().map(|&b| i128::from(b)).sum::<i128>() != 0 {
            return Err("balances do not sum to zero");
        }
        if self.balances.iter().skip(1).any(|&b| b < 0) {
            return Err("an internal account is overdrawn");
        }
        if self.entered - self.left != -i128::from(self.balances[0]) {
            return Err("external flows do not reconcile");
        }
        Ok(())
    }
}
