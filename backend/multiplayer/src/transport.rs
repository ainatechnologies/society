use std::{collections::BTreeMap, io, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{
        tcp::{OwnedReadHalf, OwnedWriteHalf},
        TcpStream,
    },
    time::{self, Instant},
};
use tokio_util::codec::{FramedRead, FramedWrite, LengthDelimitedCodec};
use uuid::Uuid;

use crate::{
    protocol::{
        ClientMessage, ErrorCode, ServerMessage, MAX_CLIENT_FRAME, MAX_SERVER_FRAME, VERSION,
    },
    room::{Rejection, Room, View},
    DEFAULT_WORLD,
};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const FRAME_CREDIT: u128 = 1_000_000_000;
const MAX_CREDIT: u128 = 12 * FRAME_CREDIT;
const FRAMES_PER_SECOND: u128 = 30;

type Reader = FramedRead<OwnedReadHalf, LengthDelimitedCodec>;
type Writer = FramedWrite<OwnedWriteHalf, LengthDelimitedCodec>;

pub(crate) async fn serve(stream: TcpStream, registry: &BTreeMap<String, Room>) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let (read, write) = stream.into_split();
    let mut read = FramedRead::new(read, codec(MAX_CLIENT_FRAME));
    let mut write = FramedWrite::new(write, codec(MAX_SERVER_FRAME));
    let hello = match time::timeout(HELLO_TIMEOUT, receive(&mut read)).await {
        Ok(result) => result?,
        Err(_) => return Ok(()),
    };
    let (version, world, resume_token, guest) = match hello {
        Some(Ok(ClientMessage::Hello {
            version,
            world,
            resume_token,
            guest,
        })) => (version, world, resume_token, guest),
        Some(Ok(_)) => return reject(&mut write, None, ErrorCode::HandshakeRequired).await,
        Some(Err(code)) => return reject(&mut write, None, code).await,
        None => return Ok(()),
    };
    if version != VERSION {
        return reject(&mut write, None, ErrorCode::InvalidVersion).await;
    }
    let world = world.unwrap_or_else(|| DEFAULT_WORLD.to_owned());
    let Some(room) = registry.get(&world) else {
        return reject(&mut write, None, ErrorCode::UnknownWorld).await;
    };
    let mut session = match room.join(resume_token, guest).await {
        Ok(session) => session,
        Err(Rejection::Protocol(code)) => return reject(&mut write, None, code).await,
        Err(Rejection::Engine(_)) => {
            return reject(&mut write, None, ErrorCode::WorldUnavailable).await
        }
    };
    send(
        &mut write,
        ServerMessage::Welcome {
            version: VERSION,
            world,
            citizen: session.citizen,
            resume_token: session.token,
        },
    )
    .await?;
    let first_view = session.view.borrow_and_update().clone();
    let mut previous = match first_view {
        Ok(view) => view,
        Err(code) => return reject(&mut write, None, code).await,
    };
    send(
        &mut write,
        ServerMessage::Snapshot {
            tick: previous.tick,
            nearby: previous.nearby.values().cloned().collect(),
            you: previous.you.clone(),
        },
    )
    .await?;
    let mut rate = Rate::new();
    let mut idle_deadline = Instant::now() + IDLE_TIMEOUT;
    loop {
        tokio::select! {
            biased;
            _ = time::sleep_until(idle_deadline) => return Ok(()),
            changed = session.view.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
                let update = session.view.borrow_and_update().clone();
                let next = match update {
                    Ok(view) => view,
                    Err(code) => return reject(&mut write, None, code).await,
                };
                if let Some(delta) = delta(&previous, &next) {
                    send(&mut write, delta).await?;
                }
                previous = next;
            }
            incoming = receive(&mut read) => {
                let Some(incoming) = incoming? else { return Ok(()); };
                if !rate.allow() {
                    return reject(&mut write, None, ErrorCode::RateLimited).await;
                }
                idle_deadline = Instant::now() + IDLE_TIMEOUT;
                match incoming {
                    Ok(ClientMessage::Act { request_id, intent }) => match room.act(&session, request_id, intent).await {
                        Ok(receipt) => send(&mut write, ServerMessage::Accepted { request_id, receipt }).await?,
                        Err(Rejection::Protocol(code @ ErrorCode::SessionExpired)) => {
                            return reject(&mut write, Some(request_id), code).await;
                        }
                        Err(Rejection::Protocol(code)) => reject(&mut write, Some(request_id), code).await?,
                        Err(Rejection::Engine(error)) => send(&mut write, ServerMessage::CommandRejected { request_id, error }).await?,
                    },
                    Ok(ClientMessage::Hello { .. }) => reject(&mut write, None, ErrorCode::AlreadyJoined).await?,
                    Ok(ClientMessage::Ping) => send(&mut write, ServerMessage::Pong).await?,
                    Err(ErrorCode::FrameTooLarge) => return reject(&mut write, None, ErrorCode::FrameTooLarge).await,
                    Err(code) => reject(&mut write, None, code).await?,
                }
            }
        }
    }
}

fn codec(max: usize) -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .max_frame_length(max)
        .new_codec()
}

async fn receive(read: &mut Reader) -> io::Result<Option<Result<ClientMessage, ErrorCode>>> {
    Ok(match read.next().await {
        Some(Ok(bytes)) => {
            Some(serde_json::from_slice(&bytes).map_err(|_| ErrorCode::InvalidMessage))
        }
        Some(Err(err)) if err.kind() == io::ErrorKind::InvalidData => {
            Some(Err(ErrorCode::FrameTooLarge))
        }
        Some(Err(err)) => return Err(err),
        None => None,
    })
}

async fn send(write: &mut Writer, message: ServerMessage) -> io::Result<()> {
    let json = serde_json::to_vec(&message)?;
    time::timeout(WRITE_TIMEOUT, write.send(json.as_slice())).await?
}

async fn reject(write: &mut Writer, request_id: Option<Uuid>, code: ErrorCode) -> io::Result<()> {
    send(write, ServerMessage::Rejected { request_id, code }).await
}

fn delta(previous: &View, next: &View) -> Option<ServerMessage> {
    let upsert: Vec<_> = next
        .nearby
        .iter()
        .filter(|(id, view)| previous.nearby.get(id) != Some(*view))
        .map(|(_, view)| view.clone())
        .collect();
    let remove: Vec<_> = previous
        .nearby
        .keys()
        .filter(|id| !next.nearby.contains_key(id))
        .copied()
        .collect();
    let you = (previous.you != next.you).then(|| next.you.clone());
    if upsert.is_empty() && remove.is_empty() && you.is_none() {
        return None;
    }
    Some(ServerMessage::Delta {
        tick: next.tick,
        upsert,
        remove,
        you,
    })
}

struct Rate {
    credit: u128,
    last: Instant,
}

impl Rate {
    fn new() -> Self {
        Self {
            credit: MAX_CREDIT,
            last: Instant::now(),
        }
    }

    fn allow(&mut self) -> bool {
        let now = Instant::now();
        self.credit =
            (self.credit + (now - self.last).as_nanos() * FRAMES_PER_SECOND).min(MAX_CREDIT);
        self.last = now;
        if self.credit < FRAME_CREDIT {
            return false;
        }
        self.credit -= FRAME_CREDIT;
        true
    }
}
