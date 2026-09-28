#[path = "../tests/support/console_server.rs"]
mod server;

use std::time::Duration;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut server = server::start().await?;
    let home = tempfile::tempdir()?;
    std::fs::write(
        home.path().join("config.toml"),
        format!("web_port = {}\n", server.address.port()),
    )?;
    println!(
        "Console fixture: cargo run -p winvm-gui -- --home {}\nF9 resizes; F10 sends an invalid rectangle. Closes after five minutes.",
        home.path().display()
    );
    let deadline = tokio::time::sleep(Duration::from_secs(300));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => return Ok(()),
            Some(event) = server.input.recv() => {
                println!("{event:?}");
                match event {
                    server::InputEvent::Key { down: true, symbol: 0xffc6 } => server.update.send(server::Update::Resize).await?,
                    server::InputEvent::Key { down: true, symbol: 0xffc7 } => server.update.send(server::Update::InvalidRectangle).await?,
                    _ => {},
                }
            },
        }
    }
}
