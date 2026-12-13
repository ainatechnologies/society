use std::{collections::BTreeSet, io};

use serde::{Deserialize, Serialize};
use serde_json::{json, value::to_raw_value};

use crate::{
    engine::{CitizenId, Command, CommandError, Engine, EngineView, Issuer, Outcome, SaveEnvelope},
    BoxError,
};

const EXTERNAL: AccountId = AccountId(0);
const MUNICIPALITY: AccountId = AccountId(1);
const STARTING_PAISA: i64 = 100;
const ENGINE_VERSION: &str = "0.1.0";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
struct AccountId(u32);

#[derive(Serialize, Deserialize)]
struct Character {
    player_id: String,
    given_name: String,
    family_name: String,
    sex: String,
    age_years: u16,
    ambition: String,
    online: bool,
    account: AccountId,
}

#[derive(Serialize, Deserialize)]
struct Transaction {
    tick: u64,
    debit: AccountId,
    credit: AccountId,
    paisa: i64,
    reason: TxReason,
}

#[derive(Serialize, Deserialize)]
enum TxReason {
    StartingSavings,
    Gift { from: CitizenId, to: CitizenId },
}

#[derive(Serialize, Deserialize)]
struct ReferenceWorld {
    name: String,
    tick: u64,
    citizens: Vec<Character>,
    accounts: Vec<i64>,
    transactions: Vec<Transaction>,
}

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum ReferenceCommand {
    CreateCharacter {
        player_id: String,
        given_name: String,
        family_name: String,
        sex: String,
        age_years: u16,
        ambition: String,
    },
    SetPresence {
        citizen: CitizenId,
        online: bool,
    },
    GiveMoney {
        from: CitizenId,
        to: CitizenId,
        amount: i64,
    },
}

pub fn reference_engine(
    name: &str,
    save: Option<SaveEnvelope>,
) -> Result<Box<dyn Engine>, BoxError> {
    let world = match save {
        None => ReferenceWorld {
            name: name.to_owned(),
            tick: 0,
            citizens: Vec::new(),
            accounts: vec![0, 0],
            transactions: Vec::new(),
        },
        Some(save) => {
            if save.format != "society-save"
                || save.format_version != 1
                || save.engine_version != ENGINE_VERSION
            {
                return Err(invalid_save("unsupported engine save format or version"));
            }
            let world: ReferenceWorld = serde_json::from_str(save.world.get())?;
            if save.state_hash != fnv1a64(serde_json::to_vec(&world)?.as_slice()) {
                return Err(invalid_save("engine state hash mismatch"));
            }
            if world.name != name || world.tick != save.tick || !world.valid() {
                return Err(invalid_save("engine save invariant failed"));
            }
            world
        }
    };
    Ok(Box::new(world))
}

impl Engine for ReferenceWorld {
    fn apply(&mut self, issuer: &Issuer, command: &Command) -> Result<Outcome, CommandError> {
        let kind = command.get("type").and_then(|value| value.as_str());
        match kind {
            Some("CreateCharacter" | "SetPresence" | "GiveMoney") => {}
            Some(_) => return Err(reject("unsupported_command")),
            None => return Err(reject("invalid_command")),
        }
        let command =
            serde_json::from_value(command.clone()).map_err(|_| reject("invalid_command"))?;
        match command {
            ReferenceCommand::CreateCharacter {
                player_id,
                given_name,
                family_name,
                sex,
                age_years,
                ambition,
            } => {
                require_system(issuer)?;
                if self.controlled_citizen(&player_id).is_some() {
                    return Err(reject("character_exists"));
                }
                let citizen = CitizenId(self.citizens.len() as u32);
                let account = AccountId(self.accounts.len() as u32);
                self.accounts.push(0);
                if let Err(err) =
                    self.transfer(EXTERNAL, account, STARTING_PAISA, TxReason::StartingSavings)
                {
                    self.accounts.pop();
                    return Err(err);
                }
                self.citizens.push(Character {
                    player_id,
                    given_name,
                    family_name,
                    sex,
                    age_years,
                    ambition,
                    online: false,
                    account,
                });
                Ok(json!({ "citizen": citizen }))
            }
            ReferenceCommand::SetPresence { citizen, online } => {
                require_system(issuer)?;
                self.citizens
                    .get_mut(citizen.0 as usize)
                    .ok_or_else(|| reject("unknown_citizen"))?
                    .online = online;
                Ok(json!({ "citizen": citizen, "online": online }))
            }
            ReferenceCommand::GiveMoney { from, to, amount } => {
                if let Issuer::Player { player_id } = issuer {
                    if self.controlled_citizen(player_id) != Some(from) {
                        return Err(reject("not_controller"));
                    }
                }
                let debit = self.citizen(from)?.account;
                let credit = self.citizen(to)?.account;
                let tx = self.transfer(debit, credit, amount, TxReason::Gift { from, to })?;
                Ok(json!({ "tx": tx }))
            }
        }
    }

    fn controlled_citizen(&self, player_id: &str) -> Option<CitizenId> {
        self.citizens
            .iter()
            .position(|citizen| citizen.player_id == player_id)
            .map(|index| CitizenId(index as u32))
    }

    fn view(&self, citizen: CitizenId) -> EngineView {
        let person = &self.citizens[citizen.0 as usize];
        let events = self
            .transactions
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, tx)| match tx.reason {
                TxReason::Gift { from, to } if citizen == from || citizen == to => Some(json!({
                    "id": index as u64,
                    "tick": tx.tick,
                    "kind": { "type": "Gift", "from": from, "to": to, "amount": tx.paisa },
                    "visibility": "Participants",
                    "importance": 1,
                    "chronicle": format!("A gift of {} paisa changed hands.", tx.paisa)
                })),
                _ => None,
            })
            .take(32)
            .collect();
        EngineView {
            citizen: json!({
                "id": citizen,
                "given_name": person.given_name,
                "family_name": person.family_name,
                "sex": person.sex,
                "age_years": person.age_years,
                "ambition": person.ambition,
                "online": person.online
            }),
            household: json!({
                "id": citizen.0,
                "savings_paisa": self.accounts[person.account.0 as usize]
            }),
            events,
        }
    }

    fn is_online(&self, citizen: CitizenId) -> bool {
        self.citizens
            .get(citizen.0 as usize)
            .is_some_and(|person| person.online)
    }

    fn tick(&mut self) -> Result<(), BoxError> {
        self.tick = self
            .tick
            .checked_add(1)
            .ok_or_else(|| io::Error::other("engine tick overflow"))?;
        Ok(())
    }

    fn save(&self) -> Result<SaveEnvelope, BoxError> {
        let world = to_raw_value(self)?;
        Ok(SaveEnvelope {
            format: "society-save".to_owned(),
            format_version: 1,
            engine_version: ENGINE_VERSION.to_owned(),
            tick: self.tick,
            state_hash: fnv1a64(world.get().as_bytes()),
            world,
        })
    }
}

impl ReferenceWorld {
    fn citizen(&self, citizen: CitizenId) -> Result<&Character, CommandError> {
        self.citizens
            .get(citizen.0 as usize)
            .ok_or_else(|| reject("unknown_citizen"))
    }

    fn transfer(
        &mut self,
        debit: AccountId,
        credit: AccountId,
        paisa: i64,
        reason: TxReason,
    ) -> Result<u64, CommandError> {
        let tx = Transaction {
            tick: self.tick,
            debit,
            credit,
            paisa,
            reason,
        };
        post(&mut self.accounts, &tx)?;
        let id = self.transactions.len() as u64;
        self.transactions.push(tx);
        Ok(id)
    }

    fn valid(&self) -> bool {
        let mut players = BTreeSet::new();
        if self.accounts.len() != self.citizens.len() + 2
            || self.accounts[MUNICIPALITY.0 as usize] != 0
            || self.citizens.iter().enumerate().any(|(index, citizen)| {
                citizen.account.0 as usize != index + 2 || !players.insert(&citizen.player_id)
            })
        {
            return false;
        }
        let mut balances = vec![0; self.accounts.len()];
        let mut funded = BTreeSet::new();
        let mut tick = 0;
        for tx in &self.transactions {
            if tx.tick < tick || tx.tick > self.tick {
                return false;
            }
            tick = tx.tick;
            let valid_reason = match tx.reason {
                TxReason::StartingSavings => {
                    tx.debit == EXTERNAL
                        && tx.credit.0 >= 2
                        && tx.paisa == STARTING_PAISA
                        && funded.insert(tx.credit.0)
                }
                TxReason::Gift { from, to } => {
                    self.citizen(from)
                        .is_ok_and(|citizen| citizen.account == tx.debit)
                        && self
                            .citizen(to)
                            .is_ok_and(|citizen| citizen.account == tx.credit)
                        && funded.contains(&tx.debit.0)
                        && funded.contains(&tx.credit.0)
                }
            };
            if !valid_reason || post(&mut balances, tx).is_err() {
                return false;
            }
        }
        funded.len() == self.citizens.len() && balances == self.accounts
    }
}

fn post(accounts: &mut [i64], tx: &Transaction) -> Result<(), CommandError> {
    if tx.paisa <= 0 || tx.debit == tx.credit {
        return Err(reject("invalid_amount"));
    }
    let debit = tx.debit.0 as usize;
    let credit = tx.credit.0 as usize;
    let source = *accounts
        .get(debit)
        .ok_or_else(|| reject("unknown_account"))?;
    let target = *accounts
        .get(credit)
        .ok_or_else(|| reject("unknown_account"))?;
    let source = source
        .checked_sub(tx.paisa)
        .ok_or_else(|| reject("balance_overflow"))?;
    if tx.debit != EXTERNAL && source < 0 {
        return Err(reject("insufficient_funds"));
    }
    let target = target
        .checked_add(tx.paisa)
        .ok_or_else(|| reject("balance_overflow"))?;
    accounts[debit] = source;
    accounts[credit] = target;
    Ok(())
}

fn require_system(issuer: &Issuer) -> Result<(), CommandError> {
    if *issuer == Issuer::System {
        Ok(())
    } else {
        Err(reject("forbidden_command"))
    }
}

fn reject(code: &str) -> CommandError {
    CommandError {
        code: code.to_owned(),
    }
}

fn invalid_save(message: &str) -> BoxError {
    io::Error::new(io::ErrorKind::InvalidData, message).into()
}

fn fnv1a64(bytes: &[u8]) -> String {
    let digest = bytes.iter().fold(0xcbf29ce484222325_u64, |digest, byte| {
        (digest ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("{digest:016x}")
}
