use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use society_sim::ids::CitizenId;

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
