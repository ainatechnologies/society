//! Server-side player identity and session credentials.

use std::{fmt, str::FromStr};

use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The backend-issued opaque `player_id` passed to the engine as a string.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct PlayerId(Uuid);

impl PlayerId {
    pub fn issue() -> Self {
        Self(Uuid::new_v4())
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for PlayerId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

/// A citizen ID issued by the engine, represented as its contract's integer ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CitizenId(pub u32);

/// A bearer credential. Persist only its fingerprint, not the credential itself.
pub struct SessionToken(Uuid);

impl SessionToken {
    pub fn issue() -> Self {
        Self(Uuid::new_v4())
    }

    /// Encode for delivery to the owning client over authenticated transport.
    pub fn expose(&self) -> String {
        self.0.to_string()
    }

    pub fn fingerprint(&self) -> [u8; 32] {
        Sha256::digest(self.0.as_bytes()).into()
    }
}

impl FromStr for SessionToken {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionToken([REDACTED])")
    }
}

/// A single-use enrollment credential, distinct from a reconnect token.
#[derive(Debug)]
pub struct GuestCredential(SessionToken);

impl GuestCredential {
    pub fn issue() -> Self {
        Self(SessionToken::issue())
    }

    pub fn expose(&self) -> String {
        self.0.expose()
    }

    pub fn fingerprint(&self) -> [u8; 32] {
        self.0.fingerprint()
    }
}

impl FromStr for GuestCredential {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerIdentity {
    pub player_id: PlayerId,
    pub citizen_id: CitizenId,
}
