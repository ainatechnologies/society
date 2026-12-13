use std::{env, path::PathBuf};

use society_multiplayer::{BoxError, Server};

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let mut args = env::args().skip(1);
    let addr = args
        .next()
        .unwrap_or_else(|| "127.0.0.1:7440".to_owned())
        .parse()?;
    let data = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("worlds"));
    let server = Server::bind(addr, data, args.collect()).await?;
    eprintln!("multiplayer listening on {}", server.local_addr()?);
    server
        .run(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
