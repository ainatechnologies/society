mod support;

use std::{
    io::{BufRead, BufReader},
    net::SocketAddr,
    path::Path,
    process::{Child, Command, Stdio},
};

use serde_json::Value;
use society_multiplayer::{
    protocol::{Receipt, ServerMessage},
    DEFAULT_WORLD,
};
use uuid::Uuid;

use support::{audit_count, database, enroll, gift, guest, hello, Client, Running};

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
