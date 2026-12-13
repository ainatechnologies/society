use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::Value;
use society_identity::{GuestCredential, SessionToken};
use society_persistence::{
    engine::{CharacterProfile, JoinCredential, LifecycleError, PersistentWorld},
    StoreError,
};
use society_sim::commands::{Command, CommandError as SimError};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

use crate::{
    engine::{CitizenId, CommandError, EngineView},
    protocol::{
        ErrorCode, GuestJoin, Intent, PlayerView, Position, Receipt, INTEREST_RADIUS, WORLD_EDGE,
    },
    simulation::{self, now},
    store::{self, Positions},
    BoxError,
};

const NETWORK_STEP: Duration = Duration::from_millis(50);
const ENGINE_STEPS: u64 = 1_200;
const COMMANDS_PER_STEP: usize = 64;

#[derive(Clone)]
pub(crate) struct Room(mpsc::Sender<Request>);

pub(crate) type WorkerHandle = JoinHandle<io::Result<()>>;

type SessionView = Result<View, ErrorCode>;

pub(crate) struct Session {
    pub(crate) citizen: CitizenId,
    pub(crate) token: Uuid,
    lease: Uuid,
    pub(crate) view: watch::Receiver<SessionView>,
}

#[derive(Clone)]
pub(crate) struct View {
    pub(crate) tick: u64,
    pub(crate) nearby: BTreeMap<CitizenId, PlayerView>,
    pub(crate) you: EngineView,
}

#[derive(Debug)]
pub(crate) enum Rejection {
    Protocol(ErrorCode),
    Engine(CommandError),
}

impl From<ErrorCode> for Rejection {
    fn from(error: ErrorCode) -> Self {
        Self::Protocol(error)
    }
}

impl From<CommandError> for Rejection {
    fn from(error: CommandError) -> Self {
        Self::Engine(error)
    }
}

type Reply<T> = oneshot::Sender<Result<T, Rejection>>;

enum Request {
    Join {
        token: Option<Uuid>,
        guest: Option<GuestJoin>,
        reply: Reply<Session>,
    },
    Act {
        citizen: CitizenId,
        lease: Uuid,
        request_id: Uuid,
        intent: Intent,
        reply: Reply<Receipt>,
    },
}

struct ActiveSession {
    token: SessionToken,
    lease: Uuid,
    view: watch::Sender<SessionView>,
}

struct Worker {
    positions: Positions,
    dir: PathBuf,
    world: PersistentWorld,
    sessions: BTreeMap<CitizenId, ActiveSession>,
    step: u64,
    dirty: bool,
}

impl Room {
    pub(crate) fn start(
        path: &Path,
        name: &str,
        failed: mpsc::UnboundedSender<()>,
    ) -> Result<(Self, WorkerHandle), BoxError> {
        let world = simulation::open(path, name)?;
        let positions = store::load(path)?;
        store::save(path, &positions)?;
        let mut worker = Worker {
            positions,
            dir: path.to_owned(),
            world,
            sessions: BTreeMap::new(),
            step: 0,
            dirty: false,
        };
        let (send, recv) = mpsc::channel(4 * COMMANDS_PER_STEP);
        let name = name.to_owned();
        let handle = thread::Builder::new()
            .name(format!("world-{name}"))
            .spawn(move || {
                let result = worker
                    .run(recv)
                    .map_err(|err| io::Error::other(format!("world {name} stopped: {err}")));
                if result.is_err() {
                    let _ = failed.send(());
                }
                result
            })?;
        Ok((Self(send), handle))
    }

    async fn request<T>(&self, request: impl FnOnce(Reply<T>) -> Request) -> Result<T, Rejection> {
        let (reply, recv) = oneshot::channel();
        self.0.try_send(request(reply)).map_err(|err| match err {
            mpsc::error::TrySendError::Full(_) => ErrorCode::ServerBusy,
            mpsc::error::TrySendError::Closed(_) => ErrorCode::WorldUnavailable,
        })?;
        recv.await
            .unwrap_or(Err(ErrorCode::WorldUnavailable.into()))
    }

    pub(crate) async fn join(
        &self,
        token: Option<Uuid>,
        guest: Option<GuestJoin>,
    ) -> Result<Session, Rejection> {
        self.request(|reply| Request::Join {
            token,
            guest,
            reply,
        })
        .await
    }

    pub(crate) async fn act(
        &self,
        session: &Session,
        request_id: Uuid,
        intent: Intent,
    ) -> Result<Receipt, Rejection> {
        self.request(|reply| Request::Act {
            citizen: session.citizen,
            lease: session.lease,
            request_id,
            intent,
            reply,
        })
        .await
    }
}

impl Worker {
    fn run(&mut self, mut recv: mpsc::Receiver<Request>) -> Result<(), BoxError> {
        let mut deadline = Instant::now() + NETWORK_STEP;
        loop {
            thread::sleep(deadline.saturating_duration_since(Instant::now()));
            self.step += 1;
            let mut moved = BTreeSet::new();
            for _ in 0..COMMANDS_PER_STEP {
                match recv.try_recv() {
                    Ok(Request::Join {
                        token,
                        guest,
                        reply,
                    }) if !reply.is_closed() => {
                        let _ = reply.send(self.join(token, guest)?);
                    }
                    Ok(Request::Act {
                        citizen,
                        lease,
                        request_id,
                        intent,
                        reply,
                    }) => {
                        let _ =
                            reply.send(self.act(citizen, lease, request_id, intent, &mut moved)?);
                    }
                    Ok(Request::Join { .. }) => {}
                    Err(mpsc::error::TryRecvError::Empty) => break,
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        for (_, session) in std::mem::take(&mut self.sessions) {
                            self.world.disconnect(&session.token, now()?)?;
                        }
                        return Ok(());
                    }
                }
            }
            let dropped: Vec<_> = self
                .sessions
                .iter()
                .filter_map(|(&citizen, session)| session.view.is_closed().then_some(citizen))
                .collect();
            if !dropped.is_empty() {
                for citizen in &dropped {
                    let session = self.sessions.remove(citizen).unwrap();
                    self.world.disconnect(&session.token, now()?)?;
                }
                self.dirty = true;
            }
            if self.step.is_multiple_of(ENGINE_STEPS) {
                self.world.run_hours(1);
                self.world.save()?;
                self.dirty = true;
            }
            if self.dirty {
                let mut expired = Vec::new();
                for (&citizen, session) in &self.sessions {
                    let next = self.view(citizen, &session.token)?;
                    let Ok(next) = next else {
                        let _ = session.view.send_replace(next);
                        expired.push(citizen);
                        continue;
                    };
                    session.view.send_if_modified(|current| {
                        if current.as_ref().is_ok_and(|current| {
                            current.nearby == next.nearby && current.you == next.you
                        }) {
                            return false;
                        }
                        *current = Ok(next);
                        true
                    });
                }
                self.dirty = !expired.is_empty();
                for citizen in expired {
                    let session = self.sessions.remove(&citizen).unwrap();
                    self.world.disconnect(&session.token, now()?)?;
                }
            }
            deadline += NETWORK_STEP;
            let now = Instant::now();
            if deadline <= now {
                deadline = now + NETWORK_STEP;
            }
        }
    }

    fn join(
        &mut self,
        token: Option<Uuid>,
        guest: Option<GuestJoin>,
    ) -> Result<Result<Session, Rejection>, BoxError> {
        let resume;
        let credential;
        let join = match (token, guest) {
            (Some(token), None) => {
                resume = token.to_string().parse::<SessionToken>()?;
                JoinCredential::Resume(&resume)
            }
            (None, Some(guest)) => {
                credential = guest.credential.to_string().parse::<GuestCredential>()?;
                JoinCredential::Guest {
                    credential: &credential,
                    profile: CharacterProfile {
                        given_name: guest.given_name,
                        family_name: guest.family_name,
                        sex: guest.sex,
                        age_years: guest.age_years,
                        ambition: guest.ambition,
                    },
                }
            }
            _ => return Ok(Err(ErrorCode::InvalidSession.into())),
        };
        let session = match self.world.join(Some(join), now()?) {
            Ok(session) => session,
            Err(LifecycleError::Store(StoreError::InvalidSession)) => {
                return Ok(Err(ErrorCode::InvalidSession.into()));
            }
            Err(LifecycleError::Store(StoreError::SessionExpired)) => {
                return Ok(Err(ErrorCode::SessionExpired.into()));
            }
            Err(LifecycleError::Store(StoreError::AlreadyOnline)) => {
                return Ok(Err(ErrorCode::AlreadyJoined.into()));
            }
            Err(LifecycleError::Command(SimError::NoHousing)) => {
                return Ok(Err(ErrorCode::WorldFull.into()));
            }
            Err(LifecycleError::Command(_)) => return Ok(Err(ErrorCode::InvalidMessage.into())),
            Err(err) => return Err(err.into()),
        };
        let citizen = CitizenId(session.identity.citizen_id.0);
        self.positions
            .entry(citizen)
            .or_insert(Position { x: 0, y: 0 });
        let token = session.token.expose().parse()?;
        let lease = Uuid::new_v4();
        let snapshot = self.view(citizen, &session.token)?;
        if let Err(code) = snapshot {
            self.sessions.remove(&citizen);
            self.world.disconnect(&session.token, now()?)?;
            self.dirty = true;
            return Ok(Err(code.into()));
        }
        let (send, view) = watch::channel(snapshot);
        self.sessions.insert(
            citizen,
            ActiveSession {
                token: session.token,
                lease,
                view: send,
            },
        );
        self.dirty = true;
        Ok(Ok(Session {
            citizen,
            token,
            lease,
            view,
        }))
    }

    fn act(
        &mut self,
        citizen: CitizenId,
        lease: Uuid,
        request_id: Uuid,
        intent: Intent,
        moved: &mut BTreeSet<CitizenId>,
    ) -> Result<Result<Receipt, Rejection>, BoxError> {
        let Some(session) = self
            .sessions
            .get(&citizen)
            .filter(|session| session.lease == lease)
        else {
            return Ok(Err(ErrorCode::InvalidSession.into()));
        };
        let receipt = match intent {
            Intent::Move { dx, dy } => {
                match self.world.session_snapshot(&session.token) {
                    Ok(_) => {}
                    Err(LifecycleError::Store(StoreError::SessionExpired)) => {
                        return Ok(Err(ErrorCode::SessionExpired.into()));
                    }
                    Err(err) => return Err(err.into()),
                }
                if dx.unsigned_abs().saturating_add(dy.unsigned_abs()) != 1 {
                    return Ok(Err(ErrorCode::InvalidMovement.into()));
                }
                if moved.contains(&citizen) {
                    return Ok(Err(ErrorCode::MovementTooFast.into()));
                }
                let position = self.positions.get_mut(&citizen).unwrap();
                let x = position.x + dx;
                let y = position.y + dy;
                if !(-WORLD_EDGE..=WORLD_EDGE).contains(&x)
                    || !(-WORLD_EDGE..=WORLD_EDGE).contains(&y)
                {
                    return Ok(Err(ErrorCode::OutOfBounds.into()));
                }
                *position = Position { x, y };
                moved.insert(citizen);
                store::save(&self.dir, &self.positions)?;
                Receipt::Applied
            }
            Intent::Command { command } => {
                if matches!(
                    command.get("type").and_then(Value::as_str),
                    Some("CreateCharacter" | "SetPresence")
                ) {
                    return Ok(Err(ErrorCode::ForbiddenCommand.into()));
                }
                let Ok(command) = serde_json::from_value::<Command>(command) else {
                    return Ok(Err(command_error("invalid_command")));
                };
                let result = match self.world.execute_once(&session.token, request_id, command) {
                    Ok(receipt) => receipt,
                    Err(LifecycleError::Command(err)) => {
                        return Ok(Err(command_error(simulation::error_code(&err))));
                    }
                    Err(LifecycleError::RequestConflict) => {
                        return Ok(Err(ErrorCode::RequestConflict.into()));
                    }
                    Err(LifecycleError::Store(StoreError::InvalidSession)) => {
                        return Ok(Err(ErrorCode::InvalidSession.into()));
                    }
                    Err(LifecycleError::Store(StoreError::SessionExpired)) => {
                        return Ok(Err(ErrorCode::SessionExpired.into()));
                    }
                    Err(err) => return Err(err.into()),
                };
                Receipt::Engine {
                    outcome: simulation::outcome(result)?,
                }
            }
        };
        self.dirty = true;
        Ok(Ok(receipt))
    }

    fn view(&self, citizen: CitizenId, token: &SessionToken) -> Result<SessionView, BoxError> {
        let (private, household) = match self.world.session_snapshot(token) {
            Ok(snapshot) => snapshot,
            Err(LifecycleError::Store(StoreError::SessionExpired)) => {
                return Ok(Err(ErrorCode::SessionExpired));
            }
            Err(err) => return Err(err.into()),
        };
        let center = self.positions[&citizen];
        let nearby = self
            .sessions
            .keys()
            .copied()
            .chain(std::iter::once(citizen))
            .filter_map(|id| {
                let position = self.positions[&id];
                let dx = position.x - center.x;
                let dy = position.y - center.y;
                (dx * dx + dy * dy <= INTEREST_RADIUS * INTEREST_RADIUS).then_some((
                    id,
                    PlayerView {
                        citizen: id,
                        position,
                    },
                ))
            })
            .collect();
        Ok(Ok(View {
            tick: self.step,
            nearby,
            you: simulation::view(private, household)?,
        }))
    }
}

fn command_error(code: &str) -> Rejection {
    CommandError {
        code: code.to_owned(),
    }
    .into()
}
