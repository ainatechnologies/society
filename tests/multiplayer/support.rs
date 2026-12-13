use std::{collections::BTreeMap, net::SocketAddr, path::Path, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use society_multiplayer::{
    engine::{CitizenId, EngineView},
    protocol::{
        ClientMessage, GuestJoin, Intent, Position, ServerMessage, MAX_SERVER_FRAME, VERSION,
    },
    Server, DEFAULT_WORLD,
};
use society_sim::citizens::{Ambition, Sex};
use tokio::{net::TcpStream, sync::oneshot, task::JoinHandle, time::timeout};
use tokio_util::codec::{Framed, LengthDelimitedCodec};
use uuid::Uuid;

pub(super) struct Running {
    pub(super) addr: SocketAddr,
    shutdown: oneshot::Sender<()>,
    pub(super) task: JoinHandle<std::io::Result<()>>,
}

impl Running {
    pub(super) async fn start(path: &Path, worlds: Vec<String>) -> Self {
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

    pub(super) async fn stop(self) {
        self.shutdown.send(()).unwrap();
        timeout(Duration::from_secs(5), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

pub(super) type Socket = Framed<TcpStream, LengthDelimitedCodec>;

pub(super) async fn connect(addr: SocketAddr) -> Socket {
    let stream = TcpStream::connect(addr).await.unwrap();
    stream.set_nodelay(true).unwrap();
    Framed::new(
        stream,
        LengthDelimitedCodec::builder()
            .max_frame_length(MAX_SERVER_FRAME)
            .new_codec(),
    )
}

pub(super) async fn write(socket: &mut Socket, message: impl serde::Serialize) {
    let json = serde_json::to_vec(&message).unwrap();
    socket.send(json.as_slice()).await.unwrap();
}

pub(super) async fn read(socket: &mut Socket) -> ServerMessage {
    let bytes = timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("timed out waiting for frame")
        .expect("server closed")
        .expect("invalid frame");
    serde_json::from_slice(&bytes).unwrap()
}

pub(super) fn hello(world: Option<&str>, resume_token: Option<Uuid>) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        world: world.map(str::to_owned),
        resume_token,
        guest: None,
    }
}

pub(super) fn guest(path: &Path, world: &str) -> GuestJoin {
    GuestJoin {
        credential: Server::issue_guest(path, world).unwrap().parse().unwrap(),
        given_name: "Farzaneh".to_owned(),
        family_name: "Daryani".to_owned(),
        sex: Sex::Female,
        age_years: 25,
        ambition: Ambition::Service,
    }
}

pub(super) fn enroll(world: Option<&str>, guest: GuestJoin) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        world: world.map(str::to_owned),
        resume_token: None,
        guest: Some(guest),
    }
}

pub(super) fn database(path: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path.join(DEFAULT_WORLD).join("world.sqlite")).unwrap()
}

pub(super) fn audit_count(db: &rusqlite::Connection) -> i64 {
    db.query_row("SELECT COUNT(*) FROM command_audit", [], |row| row.get(0))
        .unwrap()
}

pub(super) struct Client {
    pub(super) socket: Socket,
    pub(super) citizen: CitizenId,
    pub(super) token: Uuid,
    pub(super) nearby: BTreeMap<CitizenId, Position>,
    pub(super) you: Option<EngineView>,
}

impl Client {
    pub(super) async fn join(addr: SocketAddr, message: ClientMessage) -> Self {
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

    pub(super) async fn receive(&mut self) -> ServerMessage {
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

    pub(super) async fn until(&mut self, predicate: impl Fn(&Self) -> bool) {
        timeout(Duration::from_secs(5), async {
            while !predicate(self) {
                self.receive().await;
            }
        })
        .await
        .expect("expected state not replicated");
    }

    pub(super) async fn send(&mut self, request_id: Uuid, intent: Intent) {
        write(&mut self.socket, ClientMessage::Act { request_id, intent }).await;
    }

    pub(super) async fn result(&mut self, id: Uuid) -> ServerMessage {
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

    pub(super) fn balance(&self) -> i64 {
        self.you.as_ref().unwrap().household["cash"]
            .as_i64()
            .unwrap()
    }
}

pub(super) fn gift(from: CitizenId, to: CitizenId, amount: i64) -> Intent {
    Intent::Command {
        command: json!({ "type": "GiveMoney", "from": from, "to": to, "amount": amount }),
    }
}
