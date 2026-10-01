use std::{net::SocketAddr, time::Duration};

use anyhow::{Context as _, Result, bail};
use tokio::{
    io::DuplexStream,
    sync::{mpsc, oneshot},
    time::{MissedTickBehavior, interval, timeout},
};
use vnc::{PixelFormat, VncClient, VncConnector, VncEncoding, VncError, VncEvent, X11Event};

mod framebuffer;
mod input;
mod websocket;

use framebuffer::Framebuffer;
use input::HeldInput;
pub use input::{Input, MouseButton, Operation};

const CONNECTION_TIMEOUT: Duration = Duration::from_secs(15);
const INPUT_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub rgba: bytes::Bytes,
}

#[derive(Clone, Debug)]
pub enum Event {
    Connected,
    Frame(Frame),
}

/// Views Dockur's shared QEMU console at `/websockify`. Does not change VM or Windows session
/// state. Dropping the future closes its transport and stops its decoder.
pub async fn run(
    address: SocketAddr,
    input: mpsc::Receiver<Input>,
    events: mpsc::Sender<Event>,
) -> Result<()> {
    let socket = timeout(CONNECTION_TIMEOUT, websocket::connect(address))
        .await
        .context("console connection timed out")??;
    let (stream, bridge) = tokio::io::duplex(64 * 1024);
    let (shutdown, stopped) = oneshot::channel();
    let transport = websocket::bridge(socket, bridge, stopped);
    let mut held = HeldInput::default();
    tokio::pin!(transport);
    tokio::select! {
        result = &mut transport => result,
        result = session(stream, input, events, &mut held) => {
            let _ = shutdown.send(held.release_packet());
            let disconnected = timeout(INPUT_TIMEOUT, transport)
                .await
                .context("console disconnect timed out")
                .and_then(std::convert::identity);
            result.and(disconnected)
        },
    }
}

async fn session(
    stream: DuplexStream,
    mut input: mpsc::Receiver<Input>,
    events: mpsc::Sender<Event>,
    held: &mut HeldInput,
) -> Result<()> {
    let client = timeout(CONNECTION_TIMEOUT, connect(stream))
        .await
        .context("console handshake timed out")??;
    events
        .send(Event::Connected)
        .await
        .context("viewer closed")?;
    let mut framebuffer = Framebuffer::default();
    let mut refresh = interval(Duration::from_millis(16));
    refresh.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            command = input.recv() => {
                let command = command.unwrap_or(Input::Disconnect);
                if matches!(command, Input::Disconnect) {
                    return Ok(());
                }
                for event in held.apply(command) {
                    send(&client, event).await?;
                }
            }
            event = client.recv_event() => {
                match event.context("receive VM console")? {
                    VncEvent::SetResolution(size) => {
                        framebuffer.resize(size.width, size.height)?;
                        send(&client, X11Event::FullRefresh).await?;
                    }
                    VncEvent::RawImage(rect, data) => framebuffer.draw(rect, &data)?,
                    VncEvent::Copy(destination, source) => framebuffer.copy(destination, source)?,
                    VncEvent::Error(message) => bail!("decode VM console: {message}"),
                    VncEvent::Bell | VncEvent::Text(_) => {},
                    _ => bail!("the VM console sent an unnegotiated display event"),
                }
            }
            _ = refresh.tick() => {
                if framebuffer.dirty() {
                    match events.try_reserve() {
                        Ok(permit) => permit.send(Event::Frame(framebuffer.frame())),
                        Err(mpsc::error::TrySendError::Full(())) => {},
                        Err(mpsc::error::TrySendError::Closed(())) => bail!("viewer closed"),
                    }
                }
                send(&client, X11Event::Refresh).await?;
            }
        }
    }
}

async fn connect(stream: DuplexStream) -> Result<VncClient> {
    VncConnector::new(stream)
        .set_auth_method(std::future::ready(Err(VncError::NoPassword)))
        .allow_shared(true)
        .set_pixel_format(PixelFormat::rgba())
        .add_encoding(VncEncoding::Zrle)
        .add_encoding(VncEncoding::CopyRect)
        .add_encoding(VncEncoding::Raw)
        .add_encoding(VncEncoding::DesktopSizePseudo)
        .add_encoding(VncEncoding::LastRectPseudo)
        .build()?
        .try_start()
        .await
        .context("open the shared VM console")?
        .finish()
        .context("finish console handshake")
}

async fn send(client: &VncClient, event: X11Event) -> Result<()> {
    timeout(INPUT_TIMEOUT, client.input(event))
        .await
        .context("console input timed out")?
        .context("send console input")
}
