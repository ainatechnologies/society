use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::{engine::SaveEnvelope, room::TransportState, BoxError};

pub(crate) type Hash = [u8; 32];

pub(crate) fn hash(parts: &[&[u8]]) -> Hash {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update(part);
    }
    digest.finalize().into()
}

pub(crate) struct Store {
    dir: PathBuf,
    audit: File,
    count: u64,
    head: Hash,
    _lock: File,
}

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    checksum: Hash,
    body: Body,
}

#[derive(Serialize, Deserialize)]
struct Body {
    version: u32,
    engine: SaveEnvelope,
    transport: TransportState,
    audit_count: u64,
    audit_head: Hash,
}

#[derive(Serialize, Deserialize)]
struct AuditEntry {
    event: Value,
    digest: Hash,
}

impl Store {
    pub(crate) fn open(
        dir: &Path,
    ) -> Result<(Self, Option<(SaveEnvelope, TransportState)>), BoxError> {
        create_storage_dir(dir)?;
        #[cfg(unix)]
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("writer.lock"))?;
        FileExt::try_lock_exclusive(&lock)?;
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let audit = options.open(dir.join("audit.jsonl"))?;
        #[cfg(unix)]
        audit.set_permissions(fs::Permissions::from_mode(0o600))?;
        let mut store = Self {
            dir: dir.to_owned(),
            audit,
            count: 0,
            head: [0; 32],
            _lock: lock,
        };
        let checkpoint = match fs::read(dir.join("checkpoint.json")) {
            Ok(bytes) => bytes,
            Err(err)
                if err.kind() == io::ErrorKind::NotFound && store.audit.metadata()?.len() == 0 =>
            {
                return Ok((store, None));
            }
            Err(err) => return Err(err.into()),
        };
        let checkpoint: Checkpoint = serde_json::from_slice(&checkpoint)?;
        let body = checkpoint.body;
        if body.version != 1 || checkpoint.checksum != hash(&[&serde_json::to_vec(&body)?]) {
            return Err(invalid("checkpoint checksum or version mismatch"));
        }
        store.verify_audit(body.audit_count, body.audit_head)?;
        Ok((store, Some((body.engine, body.transport))))
    }

    pub(crate) fn commit(
        &mut self,
        engine: SaveEnvelope,
        transport: &TransportState,
        events: Vec<Value>,
    ) -> Result<(), BoxError> {
        let audit_changed = !events.is_empty();
        for event in events {
            self.head = hash(&[&self.head, &serde_json::to_vec(&event)?]);
            let entry = AuditEntry {
                event,
                digest: self.head,
            };
            let mut line = serde_json::to_vec(&entry)?;
            line.push(b'\n');
            self.audit.write_all(&line)?;
            self.count += 1;
        }
        if audit_changed {
            self.audit.sync_all()?;
        }
        let body = Body {
            version: 1,
            engine,
            transport: transport.clone(),
            audit_count: self.count,
            audit_head: self.head,
        };
        let checkpoint = Checkpoint {
            checksum: hash(&[&serde_json::to_vec(&body)?]),
            body,
        };
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(temp.as_file_mut(), &checkpoint)?;
        temp.as_file().sync_all()?;
        temp.persist(self.dir.join("checkpoint.json"))?;
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }

    fn verify_audit(&mut self, count: u64, expected_head: Hash) -> Result<(), BoxError> {
        let mut reader = BufReader::new(&self.audit);
        let mut line = Vec::new();
        let mut length = 0;
        for _ in 0..count {
            line.clear();
            length += reader.read_until(b'\n', &mut line)? as u64;
            if line.last() != Some(&b'\n') {
                return Err(invalid("committed audit record missing or incomplete"));
            }
            let entry: AuditEntry = serde_json::from_slice(&line)?;
            self.head = hash(&[&self.head, &serde_json::to_vec(&entry.event)?]);
            if self.head != entry.digest {
                return Err(invalid("audit chain mismatch"));
            }
        }
        if self.head != expected_head {
            return Err(invalid("audit head mismatch"));
        }
        self.count = count;
        if self.audit.metadata()?.len() != length {
            self.audit.set_len(length)?;
            self.audit.sync_all()?;
        }
        Ok(())
    }
}

fn create_storage_dir(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let parent = dir
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if parent != dir {
        create_storage_dir(parent)?;
    }
    let mut builder = DirBuilder::new();
    builder.recursive(false);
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

fn invalid(reason: &str) -> BoxError {
    io::Error::new(io::ErrorKind::InvalidData, reason).into()
}
