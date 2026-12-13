use std::{collections::BTreeMap, fs, net::SocketAddr, path::Path, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use society_multiplayer::{
    engine::{CitizenId, EngineView, SaveEnvelope},
    protocol::{
        ClientMessage, ErrorCode, Intent, Position, Receipt, ServerMessage, INTEREST_RADIUS,
        MAX_CLIENT_FRAME, MAX_SERVER_FRAME, VERSION,
    },
    reference_engine, Server, DEFAULT_WORLD,
};
use tokio::{io::AsyncWriteExt, net::TcpStream, sync::oneshot, task::JoinHandle, time::timeout};
use tokio_util::codec::{Framed, LengthDelimitedCodec};
use uuid::Uuid;

struct Running {
    addr: SocketAddr,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<std::io::Result<()>>,
}

impl Running {
    async fn start(path: &Path, worlds: Vec<String>) -> Self {
        let server = Server::bind("127.0.0.1:0".parse().unwrap(), path.to_owned(), worlds)
            .await
            .unwrap();
        let addr = server.local_addr().unwrap();
        let (shutdown, done) = oneshot::channel();
        let task = tokio::spawn(server.run(async {
            let _ = done.await;
        }));
        Self {
            addr,
            shutdown,
            task,
        }
    }

    async fn stop(self) {
        self.shutdown.send(()).unwrap();
        timeout(Duration::from_secs(5), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

type Socket = Framed<TcpStream, LengthDelimitedCodec>;

async fn connect(addr: SocketAddr) -> Socket {
    let stream = TcpStream::connect(addr).await.unwrap();
    stream.set_nodelay(true).unwrap();
    Framed::new(
        stream,
        LengthDelimitedCodec::builder()
            .max_frame_length(MAX_SERVER_FRAME)
            .new_codec(),
    )
}

async fn write(socket: &mut Socket, message: impl serde::Serialize) {
    let json = serde_json::to_vec(&message).unwrap();
    socket.send(json.as_slice()).await.unwrap();
}

async fn read(socket: &mut Socket) -> ServerMessage {
    let bytes = timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("timed out waiting for frame")
        .expect("server closed")
        .expect("invalid frame");
    serde_json::from_slice(&bytes).unwrap()
}

fn hello(world: Option<&str>, resume_token: Option<Uuid>) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        world: world.map(str::to_owned),
        resume_token,
    }
}

struct Client {
    socket: Socket,
    citizen: CitizenId,
    token: Uuid,
    nearby: BTreeMap<CitizenId, Position>,
    you: Option<EngineView>,
}

impl Client {
    async fn join(addr: SocketAddr, world: Option<&str>, token: Option<Uuid>) -> Self {
        let mut socket = connect(addr).await;
        write(&mut socket, hello(world, token)).await;
        let ServerMessage::Welcome {
            citizen,
            resume_token,
            world: actual,
            version,
        } = read(&mut socket).await
        else {
            panic!("expected welcome")
        };
        assert_eq!(world.unwrap_or(DEFAULT_WORLD), actual);
        assert_eq!(VERSION, version);
        let mut client = Self {
            socket,
            citizen,
            token: resume_token,
            nearby: BTreeMap::new(),
            you: None,
        };
        assert!(matches!(
            client.receive().await,
            ServerMessage::Snapshot { .. }
        ));
        client
    }

    async fn receive(&mut self) -> ServerMessage {
        let message = read(&mut self.socket).await;
        match &message {
            ServerMessage::Snapshot { nearby, you, .. } => {
                self.nearby = nearby
                    .iter()
                    .map(|view| (view.citizen, view.position))
                    .collect();
                self.you = Some(you.clone());
            }
            ServerMessage::Delta {
                upsert,
                remove,
                you,
                ..
            } => {
                self.nearby
                    .extend(upsert.iter().map(|view| (view.citizen, view.position)));
                for citizen in remove {
                    self.nearby.remove(citizen);
                }
                if you.is_some() {
                    self.you = you.clone();
                }
            }
            _ => {}
        }
        message
    }

    async fn until(&mut self, predicate: impl Fn(&Self) -> bool) {
        timeout(Duration::from_secs(5), async {
            while !predicate(self) {
                self.receive().await;
            }
        })
        .await
        .expect("expected state not replicated");
    }

    async fn send(&mut self, request_id: Uuid, intent: Intent) {
        write(&mut self.socket, ClientMessage::Act { request_id, intent }).await;
    }

    async fn result(&mut self, id: Uuid) -> ServerMessage {
        loop {
            match self.receive().await {
                result @ (ServerMessage::Accepted { request_id, .. }
                | ServerMessage::CommandRejected { request_id, .. }) => {
                    assert_eq!(id, request_id);
                    return result;
                }
                result @ ServerMessage::Rejected {
                    request_id: Some(request_id),
                    ..
                } => {
                    assert_eq!(id, request_id);
                    return result;
                }
                ServerMessage::Delta { .. } => {}
                unexpected => panic!("unexpected reply: {unexpected:?}"),
            }
        }
    }

    async fn act(&mut self, intent: Intent) -> ServerMessage {
        let request_id = Uuid::new_v4();
        self.send(request_id, intent).await;
        self.result(request_id).await
    }

    async fn move_x(&mut self, dx: i32) {
        for _ in 0..3 {
            match self.act(Intent::Move { dx, dy: 0 }).await {
                ServerMessage::Accepted {
                    receipt: Receipt::Applied,
                    ..
                } => return,
                ServerMessage::Rejected {
                    code: ErrorCode::MovementTooFast,
                    ..
                } => {}
                other => panic!("unexpected movement reply: {other:?}"),
            }
        }
        panic!("movement was repeatedly rate limited");
    }

    fn balance(&self) -> i64 {
        self.you.as_ref().unwrap().household["savings_paisa"]
            .as_i64()
            .unwrap()
    }

    fn events(&self) -> &[Value] {
        &self.you.as_ref().unwrap().events
    }
}

fn gift(from: CitizenId, to: CitizenId, amount: i64) -> Intent {
    Intent::Command {
        command: json!({ "type": "GiveMoney", "from": from, "to": to, "amount": amount }),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clients_share_authoritative_world_and_recover() {
    let data = tempfile::tempdir().unwrap();
    let worlds = vec!["Sarvan".to_owned()];
    let server = Running::start(data.path(), worlds.clone()).await;
    let (mut a, mut b, mut c, mut d) = tokio::join!(
        Client::join(server.addr, None, None),
        Client::join(server.addr, None, None),
        Client::join(server.addr, None, None),
        Client::join(server.addr, None, None),
    );
    let mut expected = [a.citizen, b.citizen, c.citizen, d.citizen];
    expected.sort_unstable();
    let all_present = |client: &Client| client.nearby.keys().copied().eq(expected.iter().copied());
    tokio::join!(
        a.until(all_present),
        b.until(all_present),
        c.until(all_present),
        d.until(all_present)
    );
    let isolated = Client::join(server.addr, Some("Sarvan"), None).await;
    assert_eq!(
        isolated.nearby.keys().copied().collect::<Vec<_>>(),
        vec![isolated.citizen]
    );
    assert_eq!(isolated.balance(), 100);
    assert!(isolated.events().is_empty());
    let mut invalid_resume = connect(server.addr).await;
    write(&mut invalid_resume, hello(Some("Sarvan"), Some(a.token))).await;
    assert!(matches!(
        read(&mut invalid_resume).await,
        ServerMessage::Rejected {
            code: ErrorCode::InvalidSession,
            ..
        }
    ));

    let (a_id, b_id, c_id, d_id) = (a.citizen, b.citizen, c.citizen, d.citizen);
    assert!(matches!(
        a.act(Intent::Move {
            dx: i32::MIN,
            dy: 0
        })
        .await,
        ServerMessage::Rejected {
            code: ErrorCode::InvalidMovement,
            ..
        }
    ));
    assert!(matches!(
        a.act(Intent::Command {
            command: json!({ "type": "SetPresence", "citizen": b_id, "online": false })
        })
        .await,
        ServerMessage::Rejected {
            code: ErrorCode::ForbiddenCommand,
            ..
        }
    ));
    assert!(
        matches!(a.act(Intent::Command { command: json!({ "type": "SetBalance", "citizen": a_id, "balance": 900 }) }).await,
        ServerMessage::CommandRejected { error, .. } if error.code == "unsupported_command")
    );
    write(&mut a.socket, json!({ "type": "act", "request_id": Uuid::new_v4(), "intent": { "kind": "move", "dx": 1, "dy": 0, "x": 800 } })).await;
    assert!(matches!(
        a.receive().await,
        ServerMessage::Rejected {
            code: ErrorCode::InvalidMessage,
            ..
        }
    ));

    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let ((), spoof, legitimate) = tokio::join!(
        async {
            a.send(first, gift(a_id, b_id, 80)).await;
            a.send(second, gift(a_id, c_id, 80)).await;
        },
        d.act(gift(a_id, d_id, 100)),
        c.act(gift(c_id, d_id, 10))
    );
    assert!(
        matches!(spoof, ServerMessage::CommandRejected { error, .. } if error.code == "not_controller")
    );
    assert!(matches!(
        legitimate,
        ServerMessage::Accepted {
            receipt: Receipt::Engine { .. },
            ..
        }
    ));
    let ServerMessage::Accepted { receipt, .. } = a.result(first).await else {
        panic!("gift rejected")
    };
    assert!(matches!(a.result(second).await,
        ServerMessage::CommandRejected { error, .. } if error.code == "insufficient_funds"));
    tokio::join!(
        a.until(|client| client.balance() == 20),
        b.until(|client| client.balance() == 180),
        c.until(|client| client.balance() == 90),
        d.until(|client| client.balance() == 110)
    );
    assert_eq!(a.events().len(), 1);
    assert_eq!(b.events(), a.events());
    assert_eq!(c.events().len(), 1);
    assert_eq!(d.events(), c.events());
    assert_ne!(c.events(), a.events());

    for _ in 0..=INTEREST_RADIUS {
        a.move_x(1).await;
    }
    b.until(|client| !client.nearby.contains_key(&a_id)).await;
    a.move_x(-1).await;
    b.until(|client| {
        client.nearby.get(&a_id)
            == Some(&Position {
                x: INTEREST_RADIUS,
                y: 0,
            })
    })
    .await;
    let token = a.token;
    drop(a);
    b.until(|client| !client.nearby.contains_key(&a_id)).await;
    let a = Client::join(server.addr, None, Some(token)).await;
    assert_eq!(a.citizen, a_id);
    assert_eq!(a.balance(), 20);
    assert_eq!(
        a.nearby[&a_id],
        Position {
            x: INTEREST_RADIUS,
            y: 0
        }
    );
    assert_eq!(a.you.as_ref().unwrap().citizen["online"], true);
    server.stop().await;

    let checkpoint = data.path().join(DEFAULT_WORLD).join("checkpoint.json");
    let bytes = fs::read(&checkpoint).unwrap();
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let saved = &stored["body"]["engine"];
    assert_eq!(saved["format"], "society-save");
    assert_eq!(saved["format_version"], 1);
    let accounts = saved["world"]["accounts"].as_array().unwrap();
    assert_eq!(accounts[0], -400);
    assert_eq!(accounts[1], 0);
    assert_eq!(
        accounts
            .iter()
            .map(|value| value.as_i64().unwrap())
            .sum::<i64>(),
        0
    );
    assert!(saved["world"]["citizens"]
        .as_array()
        .unwrap()
        .iter()
        .all(|citizen| citizen["online"] == false));

    let audit = data.path().join(DEFAULT_WORLD).join("audit.jsonl");
    let original_audit = fs::read_to_string(&audit).unwrap();
    assert!(original_audit.contains("\"issuer\":{\"player_id\":"));
    assert_eq!(original_audit.matches("\"type\":\"GiveMoney\"").count(), 2);
    let mut append = fs::OpenOptions::new().append(true).open(&audit).unwrap();
    std::io::Write::write_all(&mut append, b"unfinished audit record").unwrap();
    drop(append);
    let server = Running::start(data.path(), worlds).await;
    let mut a = Client::join(server.addr, None, Some(token)).await;
    assert_eq!(a.citizen, a_id);
    assert_eq!(
        a.nearby[&a_id],
        Position {
            x: INTEREST_RADIUS,
            y: 0
        }
    );
    assert_eq!(a.balance(), 20);
    a.send(first, gift(a_id, b_id, 80)).await;
    assert!(
        matches!(a.result(first).await, ServerMessage::Accepted { receipt: replay, .. } if replay == receipt)
    );
    a.send(first, gift(a_id, b_id, 5)).await;
    assert!(matches!(
        a.result(first).await,
        ServerMessage::Rejected {
            code: ErrorCode::RequestConflict,
            ..
        }
    ));
    assert_eq!(a.balance(), 20);
    let isolated = Client::join(server.addr, Some("Sarvan"), Some(isolated.token)).await;
    assert_eq!(isolated.balance(), 100);
    server.stop().await;

    let original = fs::read(&checkpoint).unwrap();
    let mut tampered: Value = serde_json::from_slice(&original).unwrap();
    tampered["body"]["engine"]["world"]["accounts"][0] = json!(0);
    fs::write(&checkpoint, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let invalid = Server::bind(
        "127.0.0.1:0".parse().unwrap(),
        data.path().to_owned(),
        vec![],
    )
    .await;
    assert!(matches!(invalid, Err(err) if err.to_string().contains("checkpoint checksum")));
    fs::write(&checkpoint, original).unwrap();
    let audit_text = fs::read_to_string(&audit).unwrap();
    assert!(!audit_text.contains("unfinished audit record"));
    fs::write(&audit, audit_text.replacen("GiveMoney", "TakeMoney", 1)).unwrap();
    let invalid = Server::bind(
        "127.0.0.1:0".parse().unwrap(),
        data.path().to_owned(),
        vec![],
    )
    .await;
    assert!(matches!(invalid, Err(err) if err.to_string().contains("audit chain mismatch")));
}

#[tokio::test]
async fn transport_enforces_frame_size_and_rate() {
    let data = tempfile::tempdir().unwrap();
    let server = Running::start(data.path(), vec![]).await;
    let mut socket = connect(server.addr).await;
    socket
        .get_mut()
        .write_all(&((MAX_CLIENT_FRAME + 1) as u32).to_be_bytes())
        .await
        .unwrap();
    assert!(matches!(
        read(&mut socket).await,
        ServerMessage::Rejected {
            code: ErrorCode::FrameTooLarge,
            ..
        }
    ));
    let mut client = Client::join(server.addr, None, None).await;
    let ping = serde_json::to_vec(&ClientMessage::Ping).unwrap();
    let mut burst = Vec::new();
    for _ in 0..64 {
        burst.extend_from_slice(&(ping.len() as u32).to_be_bytes());
        burst.extend_from_slice(&ping);
    }
    client.socket.get_mut().write_all(&burst).await.unwrap();
    loop {
        match client.receive().await {
            ServerMessage::Pong => {}
            ServerMessage::Rejected {
                code: ErrorCode::RateLimited,
                ..
            } => break,
            other => panic!("unexpected message during burst: {other:?}"),
        }
    }
    server.stop().await;
}

#[cfg(unix)]
#[tokio::test]
async fn persistence_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("nested");
    let server = Running::start(&dir, vec![]).await;
    let world = dir.join(DEFAULT_WORLD);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&world), 0o700);
    assert_eq!(mode(&world.join("checkpoint.json")), 0o600);
    assert_eq!(mode(&world.join("audit.jsonl")), 0o600);
    server.stop().await;
}

#[test]
fn engine_rejects_corrupt_v1_state_hash() {
    let mut engine = reference_engine(DEFAULT_WORLD, None).unwrap();
    engine.tick().unwrap();
    let saved = serde_json::to_vec(&engine.save().unwrap()).unwrap();
    let valid: SaveEnvelope = serde_json::from_slice(&saved).unwrap();
    assert_eq!(
        reference_engine(DEFAULT_WORLD, Some(valid))
            .unwrap()
            .save()
            .unwrap()
            .tick,
        1
    );
    let mut invalid: SaveEnvelope = serde_json::from_slice(&saved).unwrap();
    invalid.state_hash = "0000000000000000".to_owned();
    assert!(
        matches!(reference_engine(DEFAULT_WORLD, Some(invalid)), Err(err) if err.to_string().contains("engine state hash"))
    );
}

#[tokio::test]
async fn checkpoint_failure_stops_server_with_error() {
    let data = tempfile::tempdir().unwrap();
    let server = Running::start(data.path(), vec![]).await;
    let checkpoint = data.path().join(DEFAULT_WORLD).join("checkpoint.json");
    fs::remove_file(&checkpoint).unwrap();
    fs::create_dir(&checkpoint).unwrap();

    let mut socket = connect(server.addr).await;
    write(&mut socket, hello(None, None)).await;
    let error = timeout(Duration::from_secs(5), server.task)
        .await
        .expect("server did not shut down after the checkpoint failed")
        .unwrap()
        .unwrap_err();
    assert!(error.to_string().contains("world Nahrabad stopped:"));
}
