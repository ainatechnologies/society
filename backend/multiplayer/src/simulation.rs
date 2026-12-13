use std::io;

use serde_json::{json, Value};
use society_sim::{
    citizens::Controller,
    commands::{self, CommandError as SimError},
    economy::ledger::TxReason,
    generator, persistence, views, SimConfig, World,
};

use crate::{
    engine::{CitizenId, Command, CommandError, Engine, EngineView, Issuer, Outcome, SaveEnvelope},
    BoxError,
};

const INITIAL_POPULATION: u32 = 128;

struct Simulation(World);

pub(crate) fn simulation_engine(
    name: &str,
    save: Option<SaveEnvelope>,
) -> Result<Box<dyn Engine>, BoxError> {
    let world = if let Some(save) = save {
        let world = persistence::load_str(&serde_json::to_string(&save)?)?;
        if world.config.settlement_name != name {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "world name mismatch").into());
        }
        world
    } else {
        let mut config = SimConfig::new(persistence::fnv1a64(name.as_bytes()), INITIAL_POPULATION);
        config.settlement_name = name.to_owned();
        generator::generate(config)
    };
    Ok(Box::new(Simulation(world)))
}

impl Engine for Simulation {
    fn apply(&mut self, issuer: &Issuer, command: &Command) -> Result<Outcome, CommandError> {
        let command: commands::Command =
            serde_json::from_value(command.clone()).map_err(|_| CommandError {
                code: "invalid_command".to_owned(),
            })?;
        let issuer = match issuer {
            Issuer::Player { player_id } => commands::Issuer::Player {
                player_id: player_id.clone(),
            },
            Issuer::System => commands::Issuer::System,
        };
        let gift_tx =
            matches!(command, commands::Command::GiveMoney { .. }).then_some(self.0.ledger.next_tx);
        let result =
            commands::apply(&mut self.0, &issuer, command).map_err(|err| CommandError {
                code: error_code(&err).to_owned(),
            })?;
        let mut outcome = json!(result);
        if let Some(tx) = self
            .0
            .ledger
            .recent
            .back()
            .filter(|tx| Some(tx.id.0) == gift_tx && tx.reason == TxReason::Gift)
        {
            outcome["tx"] = json!(tx.id);
        }
        Ok(outcome)
    }

    fn controlled_citizen(&self, player_id: &str) -> Option<CitizenId> {
        self.0
            .citizens
            .iter()
            .find_map(|citizen| match &citizen.controller {
                Controller::Human {
                    player_id: owner, ..
                } if owner == player_id => Some(citizen.id),
                _ => None,
            })
    }

    fn view(&self, citizen: CitizenId) -> EngineView {
        let private =
            views::citizen(&self.0, citizen, true).expect("citizen was bound by the engine");
        let household = json!(views::household(&self.0, private.household));
        let events = private
            .known_events
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|event| json!(event))
            .collect();
        let mut citizen_view = json!(private);
        citizen_view["online"] = Value::Bool(self.is_online(citizen));
        EngineView {
            citizen: citizen_view,
            household,
            events,
        }
    }

    fn is_online(&self, citizen: CitizenId) -> bool {
        self.0.citizens.get(citizen.idx()).is_some_and(|person| {
            matches!(person.controller, Controller::Human { online: true, .. })
        })
    }

    fn tick(&mut self) -> Result<(), BoxError> {
        self.0.step();
        Ok(())
    }

    fn save(&self) -> Result<SaveEnvelope, BoxError> {
        Ok(persistence::to_envelope(&self.0)?)
    }
}

fn error_code(error: &SimError) -> &'static str {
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
