use std::{env, io, path::PathBuf};

use society_multiplayer::{BoxError, Server, DEFAULT_WORLD};

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let mut args = env::args().skip(1);
    let first = args.next().unwrap_or_else(|| "127.0.0.1:7440".to_owned());
    if first == "issue-guest" {
        let data = args
            .next()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("worlds"));
        let world = args.next().unwrap_or_else(|| DEFAULT_WORLD.to_owned());
        if args.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: issue-guest [data directory] [world]",
            )
            .into());
        }
        println!("{}", Server::issue_guest(&data, &world)?);
        return Ok(());
    }
    let addr = first.parse()?;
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
