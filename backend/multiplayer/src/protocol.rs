use serde::{Deserialize, Serialize};
use society_sim::citizens::{Ambition, Sex};
use uuid::Uuid;

use crate::engine::{CitizenId, Command, CommandError, EngineView, Outcome};

pub const VERSION: u16 = 3;
pub const MAX_CLIENT_FRAME: usize = 4 * 1024;
pub const MAX_SERVER_FRAME: usize = 256 * 1024;
pub const WORLD_EDGE: i32 = 1_000;
pub const INTEREST_RADIUS: i32 = 24;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientMessage {
    Hello {
        version: u16,
        world: Option<String>,
        resume_token: Option<Uuid>,
        guest: Option<GuestJoin>,
    },
    Act {
        request_id: Uuid,
        intent: Intent,
    },
    Ping,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestJoin {
    pub credential: Uuid,
    pub given_name: String,
    pub family_name: String,
    pub sex: Sex,
    pub age_years: u32,
    pub ambition: Ambition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
    Move { dx: i32, dy: i32 },
    Command { command: Command },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub citizen: CitizenId,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Receipt {
    Applied,
    Engine { outcome: Outcome },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidMessage,
    InvalidVersion,
    HandshakeRequired,
    AlreadyJoined,
    UnknownWorld,
    InvalidSession,
    SessionExpired,
    WorldFull,
    WorldUnavailable,
    ServerBusy,
    RateLimited,
    FrameTooLarge,
    InvalidMovement,
    MovementTooFast,
    OutOfBounds,
    ForbiddenCommand,
    RequestConflict,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        version: u16,
        world: String,
        citizen: CitizenId,
        resume_token: Uuid,
    },
    Snapshot {
        tick: u64,
        nearby: Vec<PlayerView>,
        you: EngineView,
    },
    Delta {
        tick: u64,
        upsert: Vec<PlayerView>,
        remove: Vec<CitizenId>,
        you: Option<EngineView>,
    },
    Accepted {
        request_id: Uuid,
        receipt: Receipt,
    },
    Rejected {
        request_id: Option<Uuid>,
        code: ErrorCode,
    },
    CommandRejected {
        request_id: Uuid,
        error: CommandError,
    },
    Pong,
}
