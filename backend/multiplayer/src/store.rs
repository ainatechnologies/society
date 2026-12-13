use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, File},
    io,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::{engine::CitizenId, protocol::Position, BoxError};

pub(crate) type Positions = BTreeMap<CitizenId, Position>;

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    checksum: [u8; 32],
    positions: Positions,
}

pub(crate) fn database(dir: &Path) -> Result<PathBuf, BoxError> {
    create_storage_dir(dir)?;
    #[cfg(unix)]
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    for legacy in ["checkpoint.json", "audit.jsonl"] {
        if dir.join(legacy).try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "legacy multiplayer saves are incompatible; use a fresh data directory",
            )
            .into());
        }
    }
    let path = dir.join("world.sqlite");
    if !path.try_exists()? && dir.join("positions.json").try_exists()? {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "missing world database").into());
    }
    Ok(path)
}

pub(crate) fn protect_database(_path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(_path, fs::Permissions::from_mode(0o600))?;
        File::open(_path.parent().unwrap_or_else(|| Path::new(".")))?.sync_all()?;
    }
    Ok(())
}

pub(crate) fn load(dir: &Path) -> Result<Positions, BoxError> {
    let bytes = match fs::read(dir.join("positions.json")) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Positions::new()),
        Err(err) => return Err(err.into()),
    };
    let checkpoint: Checkpoint = serde_json::from_slice(&bytes)?;
    if checkpoint.checksum != checksum(&checkpoint.positions)? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "position checkpoint checksum mismatch",
        )
        .into());
    }
    Ok(checkpoint.positions)
}

pub(crate) fn save(dir: &Path, positions: &Positions) -> Result<(), BoxError> {
    let checkpoint = Checkpoint {
        checksum: checksum(positions)?,
        positions: positions.clone(),
    };
    let mut temp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(temp.as_file_mut(), &checkpoint)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join("positions.json"))?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn checksum(positions: &Positions) -> Result<[u8; 32], serde_json::Error> {
    Ok(Sha256::digest(serde_json::to_vec(positions)?).into())
}

fn create_storage_dir(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let parent = dir
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        create_storage_dir(parent)?;
    }
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    match builder.create(dir) {
        Ok(()) => {
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        Err(err) => Err(err),
    }
}
