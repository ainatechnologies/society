use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

use crate::{
    engine::{
        CitizenId, Command, CommandError, Engine, EngineFactory, EngineView, Issuer, Outcome,
    },
    protocol::{ErrorCode, Intent, PlayerView, Position, Receipt, INTEREST_RADIUS, WORLD_EDGE},
    store::{hash, Hash, Store},
    BoxError,
};

const NETWORK_STEP: Duration = Duration::from_millis(50);
const ENGINE_STEPS: u64 = 1_200;
const COMMANDS_PER_STEP: usize = 64;
const MAX_PLAYERS: usize = 128;
const MAX_REQUESTS_PER_PLAYER: usize = 1_024;

#[derive(Clone)]
pub(crate) struct Room(mpsc::Sender<Request>);

pub(crate) type WorkerHandle = JoinHandle<io::Result<()>>;

pub(crate) struct Session {
    pub(crate) citizen: CitizenId,
    pub(crate) token: Uuid,
    lease: Uuid,
    pub(crate) view: watch::Receiver<View>,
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

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct TransportState {
    players: BTreeMap<CitizenId, Player>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    player_id: String,
    token_hash: Hash,
    position: Position,
    requests: BTreeMap<Uuid, RecordedRequest>,
}

#[derive(Clone, Serialize, Deserialize)]
struct RecordedRequest {
    command: Command,
    outcome: Outcome,
}

struct Worker {
    state: TransportState,
    store: Store,
    engine: Box<dyn Engine>,
    sessions: BTreeMap<CitizenId, (Uuid, watch::Sender<View>)>,
    step: u64,
    dirty: bool,
}

impl Room {
    pub(crate) fn start(
        path: &Path,
        name: &str,
        factory: EngineFactory,
        failed: mpsc::UnboundedSender<()>,
    ) -> Result<(Self, WorkerHandle), BoxError> {
        let (store, saved) = Store::open(path)?;
        let (save, state) = match saved {
            Some((save, state)) => (Some(save), state),
            None => (None, TransportState::default()),
        };
        let mut worker = Worker {
            state,
            store,
            engine: factory(name, save)?,
            sessions: BTreeMap::new(),
            step: 0,
            dirty: false,
        };
        let mut stale = Vec::new();
        for (&citizen, player) in &worker.state.players {
            if worker.engine.controlled_citizen(&player.player_id) != Some(citizen) {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidData, "invalid player binding").into(),
                );
            }
            if worker.engine.is_online(citizen) {
                stale.push(citizen);
            }
        }
        let events = worker.mark_offline(stale)?;
        worker.commit(events)?;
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

    pub(crate) async fn join(&self, token: Option<Uuid>) -> Result<Session, Rejection> {
        self.request(|reply| Request::Join { token, reply }).await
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
                    Ok(Request::Join { token, reply }) if !reply.is_closed() => {
                        let _ = reply.send(self.join(token)?);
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
                        let all = self.sessions.keys().copied().collect();
                        let events = self.mark_offline(all)?;
                        if !events.is_empty() {
                            self.commit(events)?;
                        }
                        return Ok(());
                    }
                }
            }
            let dropped: Vec<_> = self
                .sessions
                .iter()
                .filter_map(|(&citizen, (_, send))| send.is_closed().then_some(citizen))
                .collect();
            if !dropped.is_empty() {
                for citizen in &dropped {
                    self.sessions.remove(citizen);
                }
                let events = self.mark_offline(dropped)?;
                self.commit(events)?;
            }
            if self.step.is_multiple_of(ENGINE_STEPS) {
                self.engine.tick()?;
                self.commit(Vec::new())?;
            }
            if self.dirty {
                for (&citizen, (_, send)) in &self.sessions {
                    let next = self.view(citizen);
                    send.send_if_modified(|current| {
                        if current.nearby == next.nearby && current.you == next.you {
                            return false;
                        }
                        *current = next;
                        true
                    });
                }
                self.dirty = false;
            }
            deadline += NETWORK_STEP;
            let now = Instant::now();
            if deadline <= now {
                deadline = now + NETWORK_STEP;
            }
        }
    }

    fn join(&mut self, token: Option<Uuid>) -> Result<Result<Session, Rejection>, BoxError> {
        let mut events = Vec::new();
        let (citizen, token) = if let Some(token) = token {
            let key = hash(&[token.as_bytes()]);
            match self
                .state
                .players
                .iter()
                .find(|(_, player)| player.token_hash == key)
            {
                Some((&citizen, _)) => (citizen, token),
                None => return Ok(Err(ErrorCode::InvalidSession.into())),
            }
        } else {
            if self.state.players.len() >= MAX_PLAYERS {
                return Ok(Err(ErrorCode::WorldFull.into()));
            }
            let player_id = Uuid::new_v4().to_string();
            let token = Uuid::new_v4();
            let command = json!({
                "type": "CreateCharacter",
                "player_id": player_id,
                "given_name": "Farzaneh",
                "family_name": "Daryani",
                "sex": "Female",
                "age_years": 25,
                "ambition": "Service"
            });
            let outcome = match self.engine.apply(&Issuer::System, &command) {
                Ok(outcome) => outcome,
                Err(err) if err.code == "no_housing" => {
                    return Ok(Err(ErrorCode::WorldFull.into()))
                }
                Err(err) => return Ok(Err(err.into())),
            };
            events.push(system_event(&command, outcome));
            let citizen = self
                .engine
                .controlled_citizen(&player_id)
                .ok_or_else(|| io::Error::other("engine did not bind the new character"))?;
            self.state.players.insert(
                citizen,
                Player {
                    player_id,
                    token_hash: hash(&[token.as_bytes()]),
                    position: Position { x: 0, y: 0 },
                    requests: BTreeMap::new(),
                },
            );
            (citizen, token)
        };
        if !self.engine.is_online(citizen) {
            events.push(self.system(&presence(citizen, true))?);
        }
        if !events.is_empty() {
            self.commit(events)?;
        }
        let lease = Uuid::new_v4();
        let (send, view) = watch::channel(self.view(citizen));
        self.sessions.insert(citizen, (lease, send));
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
        if self.sessions.get(&citizen).map(|(id, _)| *id) != Some(lease) {
            return Ok(Err(ErrorCode::InvalidSession.into()));
        }
        let player = self.state.players.get_mut(&citizen).unwrap();
        let receipt = match intent {
            Intent::Move { dx, dy } => {
                if dx.unsigned_abs().saturating_add(dy.unsigned_abs()) != 1 {
                    return Ok(Err(ErrorCode::InvalidMovement.into()));
                }
                if moved.contains(&citizen) {
                    return Ok(Err(ErrorCode::MovementTooFast.into()));
                }
                let x = player.position.x + dx;
                let y = player.position.y + dy;
                if !(-WORLD_EDGE..=WORLD_EDGE).contains(&x)
                    || !(-WORLD_EDGE..=WORLD_EDGE).contains(&y)
                {
                    return Ok(Err(ErrorCode::OutOfBounds.into()));
                }
                player.position = Position { x, y };
                moved.insert(citizen);
                self.commit(Vec::new())?;
                Receipt::Applied
            }
            Intent::Command { command } => {
                if matches!(
                    command.get("type").and_then(Value::as_str),
                    Some("CreateCharacter" | "SetPresence")
                ) {
                    return Ok(Err(ErrorCode::ForbiddenCommand.into()));
                }
                if let Some(previous) = player.requests.get(&request_id) {
                    return if previous.command == command {
                        Ok(Ok(Receipt::Engine {
                            outcome: previous.outcome.clone(),
                        }))
                    } else {
                        Ok(Err(ErrorCode::RequestConflict.into()))
                    };
                }
                if player.requests.len() >= MAX_REQUESTS_PER_PLAYER {
                    return Ok(Err(ErrorCode::RequestLimit.into()));
                }
                let issuer = Issuer::Player {
                    player_id: player.player_id.clone(),
                };
                let outcome = match self.engine.apply(&issuer, &command) {
                    Ok(outcome) => outcome,
                    Err(err) => return Ok(Err(err.into())),
                };
                let event = json!({ "issuer": issuer, "request_id": request_id, "command": command, "outcome": outcome });
                player.requests.insert(
                    request_id,
                    RecordedRequest {
                        command,
                        outcome: outcome.clone(),
                    },
                );
                self.commit(vec![event])?;
                Receipt::Engine { outcome }
            }
        };
        Ok(Ok(receipt))
    }

    fn system(&mut self, command: &Command) -> Result<Value, BoxError> {
        let outcome = self
            .engine
            .apply(&Issuer::System, command)
            .map_err(|err| io::Error::other(format!("system command rejected: {}", err.code)))?;
        Ok(system_event(command, outcome))
    }

    fn mark_offline(&mut self, citizens: Vec<CitizenId>) -> Result<Vec<Value>, BoxError> {
        citizens
            .into_iter()
            .map(|citizen| self.system(&presence(citizen, false)))
            .collect()
    }

    fn commit(&mut self, mut events: Vec<Value>) -> Result<(), BoxError> {
        let save = self.engine.save()?;
        for event in &mut events {
            event["tick"] = json!(save.tick);
        }
        self.store.commit(save, &self.state, events)?;
        self.dirty = true;
        Ok(())
    }

    fn view(&self, citizen: CitizenId) -> View {
        let center = self.state.players[&citizen].position;
        let nearby = self
            .sessions
            .keys()
            .copied()
            .chain(std::iter::once(citizen))
            .filter_map(|id| {
                let position = self.state.players[&id].position;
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
        View {
            tick: self.step,
            nearby,
            you: self.engine.view(citizen),
        }
    }
}

fn presence(citizen: CitizenId, online: bool) -> Command {
    json!({ "type": "SetPresence", "citizen": citizen, "online": online })
}

fn system_event(command: &Command, outcome: Outcome) -> Value {
    json!({ "issuer": Issuer::System, "command": command, "outcome": outcome })
}
