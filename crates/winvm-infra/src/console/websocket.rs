use std::{net::SocketAddr, time::Duration};

use anyhow::{Context as _, Result, bail, ensure};
use futures_util::{SinkExt as _, StreamExt as _};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream},
    net::TcpStream,
    sync::oneshot,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest as _, protocol::WebSocketConfig},
};

pub(super) async fn connect(address: SocketAddr) -> Result<WebSocketStream<TcpStream>> {
    let stream = TcpStream::connect(address)
        .await
        .context("connect to the VM console; start Windows with winvm-rs up first")?;
    stream.set_nodelay(true)?;
    let mut request = format!("ws://{address}/websockify").into_client_request()?;
    request
        .headers_mut()
        .insert("Sec-WebSocket-Protocol", "binary".parse()?);
    let config = WebSocketConfig::default()
        .max_message_size(Some(64 * 1024 * 1024))
        .max_frame_size(Some(64 * 1024 * 1024));
    let (socket, response) =
        tokio_tungstenite::client_async_with_config(request, stream, Some(config))
            .await
            .context("open Dockur console WebSocket")?;
    ensure!(
        response
            .headers()
            .get("Sec-WebSocket-Protocol")
            .is_none_or(|value| value == "binary"),
        "the console requires binary WebSocket messages"
    );
    Ok(socket)
}

pub(super) async fn bridge(
    socket: WebSocketStream<TcpStream>,
    stream: DuplexStream,
    shutdown: oneshot::Receiver<Vec<u8>>,
) -> Result<()> {
    let (mut outgoing, mut incoming) = socket.split();
    let (mut read, mut write) = tokio::io::split(stream);
    let receive = async {
        while let Some(message) = incoming.next().await {
            match message.context("receive console WebSocket")? {
                Message::Binary(bytes) => match write.write_all(&bytes).await {
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
                    result => result?,
                },
                Message::Close(_) => bail!("the VM console disconnected"),
                Message::Ping(_) | Message::Pong(_) => {}
                _ => bail!("unexpected nonbinary console message"),
            }
        }
        bail!("the VM console disconnected")
    };
    let send = async {
        let mut buffer = [0; 16 * 1024];
        loop {
            let length = read.read(&mut buffer).await?;
            if length == 0 {
                break;
            }
            timeout(
                Duration::from_secs(2),
                outgoing.send(Message::Binary(buffer[..length].to_vec().into())),
            )
            .await
            .context("console write timed out")??;
        }
        // Drain the decoder's queued writes before releasing held input. Closing the
        // library client alone can discard releases still queued inside it.
        let releases = shutdown.await.context("console stopped")?;
        if !releases.is_empty() {
            outgoing.send(Message::Binary(releases.into())).await?;
        }
        outgoing.close().await.context("close console WebSocket")
    };
    tokio::pin!(send);
    tokio::select! {
        result = receive => {
            result?;
            send.await
        },
        result = &mut send => result,
    }
}
