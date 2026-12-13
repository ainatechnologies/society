//! Save and restore. A save is a JSON envelope around the complete world (including the
//! RNG state), hashed for integrity and written atomically.

use crate::world::World;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

pub const FORMAT: &str = "society-save";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct SaveEnvelope {
    pub format: String,
    pub format_version: u32,
    pub engine_version: String,
    pub tick: u64,
    pub state_hash: String,
    pub world: serde_json::Value,
}

#[derive(Debug)]
pub enum PersistenceError {
    Io(std::io::Error),
    Json(serde_json::Error),
    WrongFormat(String),
    UnsupportedVersion(u32),
    HashMismatch { expected: String, actual: String },
    Invariants(Vec<String>),
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistenceError::Io(e) => write!(f, "io: {e}"),
            PersistenceError::Json(e) => write!(f, "json: {e}"),
            PersistenceError::WrongFormat(s) => write!(f, "not a SOCIETY save (format {s:?})"),
            PersistenceError::UnsupportedVersion(v) => {
                write!(f, "unsupported save format version {v}")
            }
            PersistenceError::HashMismatch { expected, actual } => {
                write!(f, "state hash mismatch: expected {expected}, got {actual}")
            }
            PersistenceError::Invariants(v) => {
                write!(f, "{} invariant violation(s): {}", v.len(), v.join("; "))
            }
        }
    }
}

impl std::error::Error for PersistenceError {}

impl From<std::io::Error> for PersistenceError {
    fn from(e: std::io::Error) -> Self {
        PersistenceError::Io(e)
    }
}

impl From<serde_json::Error> for PersistenceError {
    fn from(e: serde_json::Error) -> Self {
        PersistenceError::Json(e)
    }
}

/// FNV-1a 64-bit.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Hash of the canonical JSON serialisation of the world. Identical worlds hash equal.
pub fn state_hash(w: &World) -> String {
    let bytes = serde_json::to_vec(w).expect("world serialises");
    format!("{:016x}", fnv1a64(&bytes))
}

pub fn to_envelope(w: &World) -> Result<SaveEnvelope, PersistenceError> {
    let value = serde_json::to_value(w)?;
    let bytes = serde_json::to_vec(&value)?;
    Ok(SaveEnvelope {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        engine_version: crate::ENGINE_VERSION.into(),
        tick: w.tick.0,
        state_hash: format!("{:016x}", fnv1a64(&bytes)),
        world: value,
    })
}

pub fn save_string(w: &World) -> Result<String, PersistenceError> {
    Ok(serde_json::to_string(&to_envelope(w)?)?)
}

/// Writes atomically: a temp file in the same directory, fsync, then rename.
pub fn save(w: &World, path: &Path) -> Result<(), PersistenceError> {
    let data = save_string(w)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let file_name = path
        .file_name()
        .map_or_else(|| "world".into(), |n| n.to_string_lossy());
    let tmp = path.with_file_name(format!(".{file_name}.{}.saving", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Upgrades older envelopes to the current format. Add a step per version bump.
fn migrate(env: SaveEnvelope) -> Result<SaveEnvelope, PersistenceError> {
    match env.format_version {
        FORMAT_VERSION => Ok(env),
        v => Err(PersistenceError::UnsupportedVersion(v)),
    }
}

pub fn load_str(data: &str) -> Result<World, PersistenceError> {
    let env: SaveEnvelope = serde_json::from_str(data)?;
    if env.format != FORMAT {
        return Err(PersistenceError::WrongFormat(env.format));
    }
    let env = migrate(env)?;
    let actual = format!("{:016x}", fnv1a64(&serde_json::to_vec(&env.world)?));
    if actual != env.state_hash {
        return Err(PersistenceError::HashMismatch {
            expected: env.state_hash,
            actual,
        });
    }
    let world: World = serde_json::from_value(env.world)?;
    let violations = crate::invariants::check(&world);
    if !violations.is_empty() {
        return Err(PersistenceError::Invariants(violations));
    }
    Ok(world)
}

pub fn load(path: &Path) -> Result<World, PersistenceError> {
    load_str(&std::fs::read_to_string(path)?)
}
