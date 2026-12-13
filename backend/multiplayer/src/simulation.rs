use std::{
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};
use society_identity::SessionToken;
use society_persistence::engine::{ExecutedCommand, PersistentWorld};
use society_sim::{commands::CommandError as SimError, persistence, SimConfig};

use crate::{
    engine::{EngineView, Outcome},
    store, BoxError,
};

const INITIAL_POPULATION: u32 = 128;

pub(crate) fn now() -> Result<i64, BoxError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?)
}

pub(crate) fn open(dir: &Path, name: &str) -> Result<PersistentWorld, BoxError> {
    let path = store::database(dir)?;
    let mut config = SimConfig::new(persistence::fnv1a64(name.as_bytes()), INITIAL_POPULATION);
    config.settlement_name = name.to_owned();
    let world = PersistentWorld::open(&path, config, now()?)?;
    store::protect_database(&path)?;
    if world.save_envelope()?.world["config"]["settlement_name"] != name {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "world name mismatch").into());
    }
    Ok(world)
}

pub(crate) fn view(world: &PersistentWorld, token: &SessionToken) -> Result<EngineView, BoxError> {
    let private = world.citizen_view(token)?;
    let household = world.household_view(token)?;
    let events = private
        .known_events
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|event| json!(event))
        .collect();
    let mut citizen = serde_json::to_value(private)?;
    citizen["online"] = Value::Bool(true);
    Ok(EngineView {
        citizen,
        household: serde_json::to_value(household)?,
        events,
    })
}

pub(crate) fn outcome(receipt: ExecutedCommand) -> Result<Outcome, BoxError> {
    let mut outcome = serde_json::to_value(receipt.outcome)?;
    if let Some(tx) = receipt.gift_transaction {
        outcome["tx"] = json!(tx);
    }
    Ok(outcome)
}

pub(crate) fn error_code(error: &SimError) -> &'static str {
    match error {
        SimError::UnknownCitizen(_) => "unknown_citizen",
        SimError::UnknownBusiness(_) => "unknown_business",
        SimError::NotAuthorized => "not_authorized",
        SimError::NotOwner => "not_owner",
        SimError::InvalidArgument(_) => "invalid_argument",
        SimError::NotEmployed => "not_employed",
        SimError::NotApplicant => "not_applicant",
        SimError::NotEmployee => "not_employee",
        SimError::BusinessClosed => "business_closed",
        SimError::NoVacancy => "no_vacancy",
        SimError::NotQualified => "not_qualified",
        SimError::InsufficientFunds => "insufficient_funds",
        SimError::NoPremises => "no_premises",
        SimError::NoHousing => "no_housing",
        SimError::AlreadyOwnsBusiness => "already_owns_business",
        SimError::Unavailable(_) => "unavailable",
    }
}
