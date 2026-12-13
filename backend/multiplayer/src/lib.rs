pub mod engine;
pub mod protocol;
mod room;
mod simulation;
mod store;
mod transport;

use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    io,
    net::SocketAddr,
    path::{Path, PathBuf},
};

use tokio::{net::TcpListener, sync::mpsc, task::JoinSet};

use crate::room::{Room, WorkerHandle};

pub const DEFAULT_WORLD: &str = "Nahrabad";
const MAX_CONNECTIONS: usize = 128;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub struct Server {
    listener: TcpListener,
    registry: BTreeMap<String, Room>,
    workers: Vec<WorkerHandle>,
    worker_failed: mpsc::UnboundedReceiver<()>,
}

impl Server {
    pub async fn bind(
        addr: SocketAddr,
        directory: PathBuf,
        additional_worlds: Vec<String>,
    ) -> Result<Self, BoxError> {
        let mut names = BTreeSet::from([DEFAULT_WORLD.to_owned()]);
        for name in additional_worlds {
            if !valid_name(&name) || !names.insert(name.clone()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid or duplicate world: {name}"),
                )
                .into());
            }
        }
        let listener = TcpListener::bind(addr).await?;
        let (failed, worker_failed) = mpsc::unbounded_channel();
        let (registry, workers) = tokio::task::spawn_blocking(move || {
            let mut registry = BTreeMap::new();
            let mut workers = Vec::new();
            for name in names {
                match Room::start(&directory.join(&name), &name, failed.clone()) {
                    Ok((room, worker)) => {
                        registry.insert(name, room);
                        workers.push(worker);
                    }
                    Err(err) => {
                        drop(registry);
                        let _ = join_workers(workers);
                        return Err(io::Error::other(format!("cannot load world {name}: {err}")));
                    }
                }
            }
            Ok((registry, workers))
        })
        .await??;
        Ok(Self {
            listener,
            registry,
            workers,
            worker_failed,
        })
    }

    /// Issue a short-lived guest credential for an offline world, from a trusted operator.
    pub fn issue_guest(directory: &Path, world: &str) -> Result<String, BoxError> {
        if !valid_name(world) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid world name").into());
        }
        let mut world = simulation::open(&directory.join(world), world)?;
        Ok(world.issue_guest_credential(simulation::now()?)?.expose())
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub async fn run(self, shutdown: impl Future<Output = ()>) -> io::Result<()> {
        let Self {
            listener,
            registry,
            workers,
            mut worker_failed,
        } = self;
        let registry = std::sync::Arc::new(registry);
        let mut connections = JoinSet::new();
        tokio::pin!(shutdown);
        let result = loop {
            tokio::select! {
                _ = &mut shutdown => break Ok(()),
                _ = worker_failed.recv() => break Ok(()),
                _ = connections.join_next(), if !connections.is_empty() => {}
                incoming = listener.accept(), if connections.len() < MAX_CONNECTIONS => match incoming {
                    Ok((stream, _)) => {
                        let registry = registry.clone();
                        connections.spawn(async move {
                            let _ = transport::serve(stream, &registry).await;
                        });
                    }
                    Err(err) => break Err(err),
                }
            }
        };
        connections.shutdown().await;
        drop(registry);
        let joined = tokio::task::spawn_blocking(move || join_workers(workers))
            .await
            .map_err(io::Error::other)?;
        result.and(joined)
    }
}

fn join_workers(workers: Vec<WorkerHandle>) -> io::Result<()> {
    let mut result = Ok(());
    for worker in workers {
        let joined = worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("world worker panicked")));
        result = result.and(joined);
    }
    result
}

fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
