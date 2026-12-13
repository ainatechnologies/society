use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use society_sim::{ids::CitizenId, persistence::SaveEnvelope};

use crate::BoxError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type")]
pub enum Issuer {
    Player { player_id: String },
    System,
}

pub type Command = Value;
pub type Outcome = Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandError {
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineView {
    pub citizen: Value,
    pub household: Value,
    pub events: Vec<Value>,
}

pub trait Engine: Send {
    fn apply(&mut self, issuer: &Issuer, command: &Command) -> Result<Outcome, CommandError>;
    fn controlled_citizen(&self, player_id: &str) -> Option<CitizenId>;
    fn view(&self, citizen: CitizenId) -> EngineView;
    fn is_online(&self, citizen: CitizenId) -> bool;
    fn tick(&mut self) -> Result<(), BoxError>;
    fn save(&self) -> Result<SaveEnvelope, BoxError>;
}

pub type EngineFactory = fn(&str, Option<SaveEnvelope>) -> Result<Box<dyn Engine>, BoxError>;
