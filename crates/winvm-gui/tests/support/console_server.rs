use std::net::SocketAddr;

use anyhow::{Context as _, Result, bail, ensure};
use bytes::BytesMut;
use flate2::{Compress, Compression, FlushCompress};
use futures_util::{SinkExt as _, StreamExt as _};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::JoinHandle,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const PIXEL_FORMAT: [u8; 16] = [32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0];

#[derive(Clone, Copy, Debug)]
pub enum Update {
    Resize,
    InvalidRectangle,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InputEvent {
    Shared(bool),
    Key { down: bool, symbol: u32 },
    Pointer { buttons: u8, x: u16, y: u16 },
    Closed,
}

pub struct Server {
    pub address: SocketAddr,
    pub input: mpsc::Receiver<InputEvent>,
    pub update: mpsc::Sender<Update>,
    task: JoinHandle<Result<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn start() -> Result<Server> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;
    let (input, receiver) = mpsc::channel(256);
    let (update, mut updates) = mpsc::channel(4);
    let task = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await?;
            let mut socket = Socket::accept(stream).await?;
            socket.handshake(&input).await?;
            let _ = serve(&mut socket, &input, &mut updates).await;
            let _ = input.send(InputEvent::Closed).await;
        }
    });
    Ok(Server {
        address,
        input: receiver,
        update,
        task,
    })
}

#[expect(
    clippy::result_large_err,
    reason = "Tungstenite fixes the error type of its handshake callback"
)]
fn upgrade(
    request: &Request,
    mut response: Response,
) -> Result<Response, tokio_tungstenite::tungstenite::handshake::server::ErrorResponse> {
    if request.uri().path() != "/websockify"
        || request
            .headers()
            .get("Sec-WebSocket-Protocol")
            .and_then(|value| value.to_str().ok())
            != Some("binary")
    {
        let mut error = tokio_tungstenite::tungstenite::http::Response::new(Some(
            "expected binary console endpoint".into(),
        ));
        *error.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::BAD_REQUEST;
        return Err(error);
    }
    response.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        tokio_tungstenite::tungstenite::http::HeaderValue::from_static("binary"),
    );
    Ok(response)
}

struct Socket {
    websocket: WebSocketStream<TcpStream>,
    bytes: BytesMut,
}

impl Socket {
    async fn accept(stream: TcpStream) -> Result<Self> {
        let websocket = tokio_tungstenite::accept_hdr_async(stream, upgrade).await?;
        Ok(Self {
            websocket,
            bytes: BytesMut::new(),
        })
    }

    async fn send(&mut self, bytes: Vec<u8>) -> Result<()> {
        self.websocket.send(Message::Binary(bytes.into())).await?;
        Ok(())
    }

    async fn read(&mut self, length: usize) -> Result<BytesMut> {
        while self.bytes.len() < length {
            match self.websocket.next().await.context("console closed")?? {
                Message::Binary(bytes) => self.bytes.extend_from_slice(&bytes),
                Message::Pong(_) => {}
                Message::Close(_) => bail!("console closed"),
                message => bail!("unexpected client message {message:?}"),
            }
        }
        Ok(self.bytes.split_to(length))
    }

    async fn handshake(&mut self, input: &mpsc::Sender<InputEvent>) -> Result<()> {
        self.send(b"RFB 003.".to_vec()).await?;
        self.send(b"008\n".to_vec()).await?;
        ensure!(&self.read(12).await?[..] == b"RFB 003.008\n", "RFB version");
        self.send(vec![1, 1]).await?;
        ensure!(self.read(1).await?[0] == 1, "no authentication expected");
        self.send(vec![0; 4]).await?;
        input
            .send(InputEvent::Shared(self.read(1).await?[0] == 1))
            .await?;
        let mut init = Vec::new();
        init.extend_from_slice(&640_u16.to_be_bytes());
        init.extend_from_slice(&360_u16.to_be_bytes());
        init.extend_from_slice(&PIXEL_FORMAT);
        init.extend_from_slice(&7_u32.to_be_bytes());
        init.extend_from_slice(b"Console");
        self.send(init).await?;
        self.websocket
            .send(Message::Ping(b"console".to_vec().into()))
            .await?;
        Ok(())
    }
}

async fn serve(
    socket: &mut Socket,
    input: &mpsc::Sender<InputEvent>,
    updates: &mut mpsc::Receiver<Update>,
) -> Result<()> {
    let mut sent = false;
    loop {
        tokio::select! {
            header = socket.read(1) => match header?[0] {
                0 => ensure!(socket.read(19).await?[3..] == PIXEL_FORMAT, "expected RGBA pixel format"),
                2 => {
                    let header = socket.read(3).await?;
                    let count = usize::from(u16::from_be_bytes([header[1], header[2]]));
                    let encodings = socket.read(count * 4).await?;
                    ensure!(encodings.as_chunks::<4>().0.contains(&16_i32.to_be_bytes()), "ZRLE was not negotiated");
                }
                3 => {
                    socket.read(9).await?;
                    if !sent { socket.send(desktop()?).await?; sent = true; }
                }
                4 => {
                    let bytes = socket.read(7).await?;
                    input.send(InputEvent::Key { down: bytes[0] == 1, symbol: u32::from_be_bytes(bytes[3..7].try_into()?) }).await?;
                }
                5 => {
                    let bytes = socket.read(5).await?;
                    input.send(InputEvent::Pointer { buttons: bytes[0], x: u16::from_be_bytes([bytes[1], bytes[2]]), y: u16::from_be_bytes([bytes[3], bytes[4]]) }).await?;
                }
                value => bail!("unexpected RFB client message {value}"),
            },
            Some(update) = updates.recv() => socket.send(update_packet(update)).await?,
        }
    }
}

fn rectangle(packet: &mut Vec<u8>, x: u16, y: u16, width: u16, height: u16, encoding: i32) {
    for value in [x, y, width, height] {
        packet.extend_from_slice(&value.to_be_bytes());
    }
    packet.extend_from_slice(&encoding.to_be_bytes());
}

fn desktop() -> Result<Vec<u8>> {
    let mut tiles = Vec::new();
    for (x, y) in (0..360)
        .step_by(64)
        .flat_map(|y| (0..640).step_by(64).map(move |x| (x, y)))
    {
        tiles.push(0);
        for row in y..(y + 64).min(360) {
            for column in x..(x + 64).min(640) {
                let color = match (column < 320, row < 180) {
                    (true, true) => [220, 50, 70],
                    (false, true) => [35, 180, 110],
                    (true, false) => [45, 100, 220],
                    (false, false) => [240, 180, 40],
                };
                tiles.extend_from_slice(&color);
            }
        }
    }
    let mut compressed = Vec::with_capacity(tiles.len() + 1024);
    Compress::new(Compression::fast(), true).compress_vec(
        &tiles,
        &mut compressed,
        FlushCompress::Sync,
    )?;
    let mut packet = vec![0, 0, 0, 1];
    rectangle(&mut packet, 0, 0, 640, 360, 16);
    packet.extend_from_slice(&u32::try_from(compressed.len())?.to_be_bytes());
    packet.extend_from_slice(&compressed);
    Ok(packet)
}

fn update_packet(update: Update) -> Vec<u8> {
    let mut packet = vec![0, 0, 0, 1];
    match update {
        Update::Resize => {
            packet[3] = 2;
            rectangle(&mut packet, 0, 0, 2, 1, -223);
            rectangle(&mut packet, 0, 0, 2, 1, 0);
            packet.extend_from_slice(&[255, 0, 0, 0, 0, 255, 0, 0]);
        }
        Update::InvalidRectangle => {
            rectangle(&mut packet, 640, 0, 1, 1, 0);
            packet.extend_from_slice(&[0; 4]);
        }
    }
    packet
}
