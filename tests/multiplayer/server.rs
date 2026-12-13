use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader},
    net::SocketAddr,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use society_multiplayer::{
    engine::{CitizenId, EngineView},
    protocol::{
        ClientMessage, ErrorCode, GuestJoin, Intent, Position, Receipt, ServerMessage,
        INTEREST_RADIUS, MAX_CLIENT_FRAME, MAX_SERVER_FRAME, VERSION,
    },
    Server, DEFAULT_WORLD,
};
use society_sim::{
    citizens::{Ambition, Controller, Sex},
    economy::ledger::TxReason,
    generator, invariants, persistence, SimConfig,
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
        guest: None,
    }
}

fn guest(path: &Path, world: &str) -> GuestJoin {
    GuestJoin {
        credential: Server::issue_guest(path, world).unwrap().parse().unwrap(),
        given_name: "Farzaneh".to_owned(),
        family_name: "Daryani".to_owned(),
        sex: Sex::Female,
        age_years: 25,
        ambition: Ambition::Service,
    }
}

fn enroll(world: Option<&str>, guest: GuestJoin) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        world: world.map(str::to_owned),
        resume_token: None,
        guest: Some(guest),
    }
}

fn database(path: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path.join(DEFAULT_WORLD).join("world.sqlite")).unwrap()
}

fn audit_count(db: &rusqlite::Connection) -> i64 {
    db.query_row("SELECT COUNT(*) FROM command_audit", [], |row| row.get(0))
        .unwrap()
}

struct Client {
    socket: Socket,
    citizen: CitizenId,
    token: Uuid,
    nearby: BTreeMap<CitizenId, Position>,
    you: Option<EngineView>,
}

impl Client {
    async fn join(addr: SocketAddr, message: ClientMessage) -> Self {
        let ClientMessage::Hello { world, .. } = &message else {
            panic!("expected hello");
        };
        let expected = world.as_deref().unwrap_or(DEFAULT_WORLD);
        let mut socket = connect(addr).await;
        write(&mut socket, &message).await;
        let ServerMessage::Welcome {
            citizen,
            resume_token,
            world: actual,
            version,
        } = read(&mut socket).await
        else {
            panic!("expected welcome")
        };
        assert_eq!(expected, actual);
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
        self.you.as_ref().unwrap().household["cash"]
            .as_i64()
            .unwrap()
    }

    fn events(&self) -> &[Value] {
        &self.you.as_ref().unwrap().events
    }

    fn gifts(&self) -> Vec<&Value> {
        self.events()
            .iter()
            .filter(|event| event["text"].as_str().unwrap().contains(" gave "))
            .collect()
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
    let [a_guest, b_guest, c_guest, d_guest] =
        std::array::from_fn(|_| guest(data.path(), DEFAULT_WORLD));
    let isolated_guest = guest(data.path(), "Sarvan");
    let server = Running::start(data.path(), worlds.clone()).await;
    let (mut a, mut b, mut c, mut d) = tokio::join!(
        Client::join(server.addr, enroll(None, a_guest)),
        Client::join(server.addr, enroll(None, b_guest)),
        Client::join(server.addr, enroll(None, c_guest)),
        Client::join(server.addr, enroll(None, d_guest)),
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
    let initial = a.balance();
    assert!(initial > 20);
    assert_eq!(b.balance(), initial);
    assert_eq!(c.balance(), initial);
    assert_eq!(d.balance(), initial);
    let amount = initial * 4 / 5;
    let isolated = Client::join(server.addr, enroll(Some("Sarvan"), isolated_guest)).await;
    assert_eq!(
        isolated.nearby.keys().copied().collect::<Vec<_>>(),
        vec![isolated.citizen]
    );
    assert_eq!(isolated.balance(), initial);
    assert!(isolated.gifts().is_empty());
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
        ServerMessage::CommandRejected { error, .. } if error.code == "invalid_command")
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
            a.send(first, gift(a_id, b_id, amount)).await;
            a.send(second, gift(a_id, c_id, amount)).await;
        },
        d.act(gift(a_id, d_id, 100)),
        c.act(gift(c_id, d_id, 10))
    );
    assert!(
        matches!(spoof, ServerMessage::CommandRejected { error, .. } if error.code == "not_authorized")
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
    let Receipt::Engine { outcome } = &receipt else {
        panic!("expected an engine receipt for the gift")
    };
    let gift_tx = outcome["tx"]
        .as_u64()
        .expect("gift receipt includes the ledger transaction ID");
    assert!(matches!(a.result(second).await,
        ServerMessage::CommandRejected { error, .. } if error.code == "insufficient_funds"));
    tokio::join!(
        a.until(|client| client.balance() == initial - amount),
        b.until(|client| client.balance() == initial + amount),
        c.until(|client| client.balance() == initial - 10),
        d.until(|client| client.balance() == initial + 10)
    );
    assert_eq!(a.gifts().len(), 1);
    assert_eq!(a.gifts()[0]["event"], b.gifts()[0]["event"]);
    assert_eq!(b.gifts().len(), 1);
    assert_eq!(c.gifts().len(), 1);
    assert_eq!(c.gifts()[0]["event"], d.gifts()[0]["event"]);
    assert_eq!(d.gifts().len(), 1);
    assert_ne!(c.gifts()[0]["event"], a.gifts()[0]["event"]);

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
    let a = Client::join(server.addr, hello(None, Some(token))).await;
    assert_ne!(a.token, token);
    assert_eq!(a.citizen, a_id);
    assert_eq!(a.balance(), initial - amount);
    assert_eq!(
        a.nearby[&a_id],
        Position {
            x: INTEREST_RADIUS,
            y: 0
        }
    );
    assert_eq!(a.you.as_ref().unwrap().citizen["online"], true);
    server.stop().await;

    let token = a.token;
    let db = database(data.path());
    let bytes: Vec<u8> = db
        .query_row("SELECT envelope FROM checkpoint WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["format"], "society-save");
    assert_eq!(saved["format_version"], persistence::FORMAT_VERSION);
    let world = persistence::load_str(&saved.to_string()).unwrap();
    assert_eq!(world.config.settlement_name, DEFAULT_WORLD);
    assert_eq!(world.ledger.total(), 0);
    let tx = world
        .ledger
        .recent
        .iter()
        .find(|tx| tx.id.0 == gift_tx)
        .unwrap();
    assert_eq!(tx.reason, TxReason::Gift);
    assert_eq!(tx.amount, amount);
    assert_eq!(
        tx.from,
        world.households[world.citizen(a_id).household.idx()].account
    );
    assert_eq!(
        tx.to,
        world.households[world.citizen(b_id).household.idx()].account
    );
    let violations = invariants::check(&world);
    assert!(violations.is_empty(), "{violations:?}");
    assert_eq!(world.citizen_cash(a_id), initial - amount);
    for citizen in [a_id, b_id, c_id, d_id] {
        assert!(matches!(
            world.citizen(citizen).controller,
            Controller::Human { online: false, .. }
        ));
    }

    assert_eq!(audit_count(&db), 2);
    drop(db);
    let server = Running::start(data.path(), worlds).await;
    let mut a = Client::join(server.addr, hello(None, Some(token))).await;
    assert_eq!(a.citizen, a_id);
    assert_eq!(
        a.nearby[&a_id],
        Position {
            x: INTEREST_RADIUS,
            y: 0
        }
    );
    assert_eq!(a.balance(), initial - amount);
    a.send(first, gift(a_id, b_id, amount)).await;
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
    assert_eq!(a.balance(), initial - amount);
    let isolated = Client::join(server.addr, hello(Some("Sarvan"), Some(isolated.token))).await;
    assert_eq!(isolated.balance(), initial);
    server.stop().await;

    let db = database(data.path());
    assert_eq!(audit_count(&db), 2);
    let original: Vec<u8> = db
        .query_row("SELECT envelope FROM checkpoint WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    let mut tampered: Value = serde_json::from_slice(&original).unwrap();
    tampered["world"]["tick"] = json!(999);
    db.execute(
        "UPDATE checkpoint SET envelope = ?1",
        [serde_json::to_vec(&tampered).unwrap()],
    )
    .unwrap();
    drop(db);
    let invalid = Server::bind(
        "127.0.0.1:0".parse().unwrap(),
        data.path().to_owned(),
        vec![],
    )
    .await;
    assert!(matches!(invalid, Err(err) if err.to_string().contains("state hash mismatch")));
    let db = database(data.path());
    db.execute("UPDATE checkpoint SET envelope = ?1", [original])
        .unwrap();
    drop(db);
    let positions = data.path().join(DEFAULT_WORLD).join("positions.json");
    let mut tampered: Value = serde_json::from_slice(&fs::read(&positions).unwrap()).unwrap();
    tampered["positions"][a_id.0.to_string()]["x"] = json!(999);
    fs::write(&positions, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let invalid = Server::bind(
        "127.0.0.1:0".parse().unwrap(),
        data.path().to_owned(),
        vec![],
    )
    .await;
    assert!(
        matches!(invalid, Err(err) if err.to_string().contains("position checkpoint checksum"))
    );
}

#[tokio::test]
async fn handshake_requires_v3_and_an_issued_credential() {
    let data = tempfile::tempdir().unwrap();
    let issued = guest(data.path(), DEFAULT_WORLD);
    let server = Running::start(data.path(), vec![]).await;
    let mut socket = connect(server.addr).await;
    write(&mut socket, json!({"type": "hello", "version": 2})).await;
    assert!(matches!(
        read(&mut socket).await,
        ServerMessage::Rejected {
            code: ErrorCode::InvalidVersion,
            ..
        }
    ));
    let unissued = GuestJoin {
        credential: Uuid::new_v4(),
        ..issued.clone()
    };
    for message in [hello(None, None), enroll(None, unissued)] {
        let mut socket = connect(server.addr).await;
        write(&mut socket, message).await;
        assert!(matches!(
            read(&mut socket).await,
            ServerMessage::Rejected {
                code: ErrorCode::InvalidSession,
                ..
            }
        ));
    }
    let mut client = Client::join(server.addr, enroll(None, issued.clone())).await;
    assert_eq!(
        client.you.as_ref().unwrap().citizen["name"],
        "Farzaneh Daryani"
    );
    let citizen = client.citizen;
    assert!(matches!(
        client.act(gift(citizen, citizen, 0)).await,
        ServerMessage::CommandRejected { .. }
    ));
    for (message, expected) in [
        (enroll(None, issued), ErrorCode::InvalidSession),
        (hello(None, Some(client.token)), ErrorCode::AlreadyJoined),
    ] {
        let mut socket = connect(server.addr).await;
        write(&mut socket, message).await;
        assert!(
            matches!(read(&mut socket).await, ServerMessage::Rejected { code, .. } if code == expected)
        );
    }
    server.stop().await;
}

async fn lose_welcome(
    addr: SocketAddr,
    message: ClientMessage,
    observer: &mut Client,
) -> CitizenId {
    let mut socket = connect(addr).await;
    write(&mut socket, message).await;
    observer.until(|client| client.nearby.len() == 2).await;
    let citizen = *observer
        .nearby
        .keys()
        .find(|id| **id != observer.citizen)
        .unwrap();
    drop(socket);
    observer
        .until(|client| !client.nearby.contains_key(&citizen))
        .await;
    citizen
}

#[tokio::test]
async fn lost_welcome_allows_guest_and_resume_retries_across_restart() {
    let data = tempfile::tempdir().unwrap();
    let observer_guest = guest(data.path(), DEFAULT_WORLD);
    let guest_hello = enroll(None, guest(data.path(), DEFAULT_WORLD));
    let server = Running::start(data.path(), vec![]).await;
    let mut observer = Client::join(server.addr, enroll(None, observer_guest)).await;
    let citizen = lose_welcome(server.addr, guest_hello.clone(), &mut observer).await;
    assert_eq!(
        lose_welcome(server.addr, guest_hello.clone(), &mut observer).await,
        citizen
    );
    let observer_token = observer.token;
    server.stop().await;

    let server = Running::start(data.path(), vec![]).await;
    let mut observer = Client::join(server.addr, hello(None, Some(observer_token))).await;
    let client = Client::join(server.addr, guest_hello).await;
    assert_eq!(client.citizen, citizen);
    let resume_hello = hello(None, Some(client.token));
    drop(client);
    observer
        .until(|client| !client.nearby.contains_key(&citizen))
        .await;
    assert_eq!(
        lose_welcome(server.addr, resume_hello.clone(), &mut observer).await,
        citizen
    );
    server.stop().await;

    let server = Running::start(data.path(), vec![]).await;
    let client = Client::join(server.addr, resume_hello).await;
    assert_eq!(client.citizen, citizen);
    server.stop().await;
}

#[tokio::test]
async fn online_move_and_work_shift_use_the_authenticated_command_path() {
    let data = tempfile::tempdir().unwrap();
    let credential = guest(data.path(), DEFAULT_WORLD);
    let server = Running::start(data.path(), vec![]).await;
    let mut client = Client::join(server.addr, enroll(None, credential)).await;
    let citizen = client.citizen;
    assert_ne!(client.you.as_ref().unwrap().citizen["location"], "Square");
    assert!(matches!(
        client
            .act(Intent::Command {
                command: json!({ "type": "Move", "citizen": citizen, "location": "Square" }),
            })
            .await,
        ServerMessage::Accepted {
            receipt: Receipt::Engine { .. },
            ..
        }
    ));
    client
        .until(|client| client.you.as_ref().unwrap().citizen["location"] == "Square")
        .await;
    assert_eq!(client.nearby[&citizen], Position { x: 0, y: 0 });
    assert!(matches!(
        client.act(Intent::Command {
            command: json!({ "type": "WorkShift", "citizen": citizen }),
        }).await,
        ServerMessage::CommandRejected { error, .. } if error.code == "not_employed"
    ));
    server.stop().await;
}

#[tokio::test]
async fn expired_sessions_are_rejected_and_closed_without_stopping_the_world() {
    let data = tempfile::tempdir().unwrap();
    let [a_guest, b_guest, c_guest, d_guest] =
        std::array::from_fn(|_| guest(data.path(), DEFAULT_WORLD));
    let server = Running::start(data.path(), vec![]).await;
    let (mut a, mut b, mut c, mut d) = tokio::join!(
        Client::join(server.addr, enroll(None, a_guest)),
        Client::join(server.addr, enroll(None, b_guest)),
        Client::join(server.addr, enroll(None, c_guest)),
        Client::join(server.addr, enroll(None, d_guest)),
    );
    b.until(|client| client.nearby.len() == 4).await;
    let db = database(data.path());
    let expire = |citizen: CitizenId| {
        assert_eq!(
            db.execute(
                "UPDATE players SET token_expires_at = 0 WHERE citizen_id = ?1",
                [citizen.0],
            )
            .unwrap(),
            1
        );
    };

    let (a_id, a_token) = (a.citizen, a.token);
    let first = Uuid::new_v4();
    expire(a_id);
    a.send(first, gift(a_id, b.citizen, 10)).await;
    assert!(matches!(
        a.result(first).await,
        ServerMessage::Rejected { request_id: Some(id), code: ErrorCode::SessionExpired } if id == first
    ));
    assert_closed(&mut a.socket).await;
    assert_eq!(audit_count(&db), 0);
    b.until(|client| !client.nearby.contains_key(&a_id)).await;

    let mut resume = connect(server.addr).await;
    write(&mut resume, hello(None, Some(a_token))).await;
    assert!(matches!(
        read(&mut resume).await,
        ServerMessage::Rejected {
            request_id: None,
            code: ErrorCode::SessionExpired
        }
    ));
    assert_closed(&mut resume).await;

    let d_id = d.citizen;
    expire(d_id);
    assert!(matches!(
        d.act(Intent::Move { dx: 1, dy: 0 }).await,
        ServerMessage::Rejected {
            request_id: Some(_),
            code: ErrorCode::SessionExpired
        }
    ));
    assert_closed(&mut d.socket).await;
    b.until(|client| !client.nearby.contains_key(&d_id)).await;

    let c_id = c.citizen;
    expire(c_id);
    b.move_x(1).await;
    let rejection = loop {
        match c.receive().await {
            ServerMessage::Delta { .. } => {}
            reply => break reply,
        }
    };
    assert!(matches!(
        rejection,
        ServerMessage::Rejected {
            request_id: None,
            code: ErrorCode::SessionExpired
        }
    ));
    assert_closed(&mut c.socket).await;
    b.until(|client| !client.nearby.contains_key(&c_id)).await;
    b.move_x(-1).await;
    server.stop().await;
}

async fn assert_closed(socket: &mut Socket) {
    assert!(timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn transport_enforces_frame_size_and_rate() {
    let data = tempfile::tempdir().unwrap();
    let credential = guest(data.path(), DEFAULT_WORLD);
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
    let mut client = Client::join(server.addr, enroll(None, credential)).await;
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
    assert_eq!(mode(&world.join("positions.json")), 0o600);
    assert_eq!(mode(&world.join("world.sqlite")), 0o600);
    server.stop().await;
}

#[test]
fn engine_rejects_corrupt_state_hash() {
    let mut world = generator::generate(SimConfig::new(42, 16));
    world.step();
    let mut invalid = persistence::to_envelope(&world).unwrap();
    let valid = persistence::load_str(&serde_json::to_string(&invalid).unwrap()).unwrap();
    assert_eq!(valid.tick.0, 1);
    invalid.state_hash = "0000000000000000".to_owned();
    assert!(matches!(
        persistence::load_str(&serde_json::to_string(&invalid).unwrap()),
        Err(persistence::PersistenceError::HashMismatch { .. })
    ));
}

#[tokio::test]
async fn checkpoint_failure_stops_server_with_error() {
    let data = tempfile::tempdir().unwrap();
    let credential = guest(data.path(), DEFAULT_WORLD);
    let server = Running::start(data.path(), vec![]).await;
    let mut client = Client::join(server.addr, enroll(None, credential)).await;
    let checkpoint = data.path().join(DEFAULT_WORLD).join("positions.json");
    fs::remove_file(&checkpoint).unwrap();
    fs::create_dir(&checkpoint).unwrap();

    client
        .send(Uuid::new_v4(), Intent::Move { dx: 1, dy: 0 })
        .await;
    let error = timeout(Duration::from_secs(5), server.task)
        .await
        .expect("server did not shut down after the checkpoint failed")
        .unwrap()
        .unwrap_err();
    assert!(error.to_string().contains("world Nahrabad stopped:"));
}

#[tokio::test]
async fn a_world_without_vacant_housing_still_resumes_players() {
    let data = tempfile::tempdir().unwrap();
    let first = guest(data.path(), DEFAULT_WORLD);
    let credentials: Vec<_> = (0..128)
        .map(|_| guest(data.path(), DEFAULT_WORLD))
        .collect();
    let server = Running::start(data.path(), vec![]).await;
    let existing = Client::join(server.addr, enroll(None, first)).await;
    let token = existing.token;
    let citizen = existing.citizen;
    drop(existing);
    for credential in credentials {
        let mut socket = connect(server.addr).await;
        write(&mut socket, enroll(None, credential)).await;
        match read(&mut socket).await {
            ServerMessage::Welcome { .. } => {}
            ServerMessage::Rejected {
                code: ErrorCode::WorldFull,
                ..
            } => {
                let resumed = Client::join(server.addr, hello(None, Some(token))).await;
                assert_eq!(resumed.citizen, citizen);
                server.stop().await;
                return;
            }
            other => panic!("unexpected join reply: {other:?}"),
        }
    }
    panic!("expected the generated world to run out of housing");
}

struct ServerProcess(Child);

impl ServerProcess {
    fn start(path: &Path) -> (Self, SocketAddr) {
        let mut process = Self(
            Command::new(env!("CARGO_BIN_EXE_society-multiplayer"))
                .arg("127.0.0.1:0")
                .arg(path)
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut line = String::new();
        let mut output = BufReader::new(process.0.stderr.take().unwrap());
        output.read_line(&mut line).unwrap();
        let addr = line
            .trim()
            .strip_prefix("multiplayer listening on ")
            .unwrap_or_else(|| panic!("server failed to start: {line}"))
            .parse()
            .unwrap();
        (process, addr)
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn committed_gift_retries_after_process_crash_without_reading_the_ack() {
    let data = tempfile::tempdir().unwrap();
    let a_guest = guest(data.path(), DEFAULT_WORLD);
    let b_guest = guest(data.path(), DEFAULT_WORLD);
    let (process, addr) = ServerProcess::start(data.path());
    let (mut a, mut b) = tokio::join!(
        Client::join(addr, enroll(None, a_guest)),
        Client::join(addr, enroll(None, b_guest)),
    );
    let (a_id, b_id) = (a.citizen, b.citizen);
    let (a_token, b_token) = (a.token, b.token);
    let (a_initial, b_initial) = (a.balance(), b.balance());
    let request = Uuid::new_v4();
    a.send(request, gift(a_id, b_id, 10)).await;
    b.until(|client| client.balance() == b_initial + 10).await;
    drop(process);
    drop((a, b));

    let db = database(data.path());
    assert_eq!(audit_count(&db), 1);
    let stored: Vec<u8> = db
        .query_row(
            "SELECT receipt FROM command_receipts WHERE request_id = ?1",
            [request.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let stored: Value = serde_json::from_slice(&stored).unwrap();
    drop(db);

    let server = Running::start(data.path(), vec![]).await;
    let (mut a, b) = tokio::join!(
        Client::join(server.addr, hello(None, Some(a_token))),
        Client::join(server.addr, hello(None, Some(b_token))),
    );
    assert_eq!(a.citizen, a_id);
    assert_eq!(b.citizen, b_id);
    a.send(request, gift(a_id, b_id, 10)).await;
    let ServerMessage::Accepted {
        receipt: Receipt::Engine { outcome },
        ..
    } = a.result(request).await
    else {
        panic!("committed command did not replay");
    };
    assert!(stored["gift_transaction"].is_u64());
    assert_eq!(outcome["tx"], stored["gift_transaction"]);
    assert_eq!(a.balance(), a_initial - 10);
    assert_eq!(b.balance(), b_initial + 10);
    server.stop().await;
    assert_eq!(audit_count(&database(data.path())), 1);
}
