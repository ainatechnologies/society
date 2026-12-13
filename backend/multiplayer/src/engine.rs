use serde::{Deserialize, Serialize};
use serde_json::{value::RawValue, Value};

use crate::BoxError;

#[derive(Clone, Copy, Debug, PartialOrd, Ord, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CitizenId(pub u32);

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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveEnvelope {
    pub format: String,
    pub format_version: u32,
    pub engine_version: String,
    pub tick: u64,
    pub state_hash: String,
    pub world: Box<RawValue>,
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
