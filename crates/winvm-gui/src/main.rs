mod desktop;

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use anyhow::Result;
use clap::Parser;
use iced::{
    Element, Fill, Subscription, Task, Theme,
    futures::SinkExt as _,
    widget::{button, column, container, image, row, text},
};
use tokio::sync::mpsc;
use winvm_infra::{
    console::{self, Input},
    dockur::DockurConfig,
};

#[derive(Parser)]
#[command(version, about = "Native viewer for the Windows VM console")]
struct Arguments {
    /// Runtime home; overrides `WINVM_RS_HOME` and the default data directory.
    #[arg(long)]
    home: Option<PathBuf>,
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let config = DockurConfig::resolve(arguments.home)?;
    let address = config.console_address().into();
    iced::application(move || Viewer::new(address), Viewer::update, Viewer::view)
        .title("WinVM — Windows console")
        .theme(Theme::Dark)
        .subscription(Viewer::subscription)
        .window_size((1120, 760))
        .exit_on_close_request(false)
        .run()?;
    Ok(())
}

struct Viewer {
    address: SocketAddr,
    status: String,
    connection: Option<Connection>,
    generation: u64,
    desktop: Option<(image::Handle, u16, u16)>,
    exiting: bool,
}

struct Connection {
    state: ConnectionState,
    task: iced::task::Handle,
}

enum ConnectionState {
    Active(mpsc::Sender<Input>),
    Stopping { status: String },
}

impl Connection {
    fn input(&self) -> Option<&mpsc::Sender<Input>> {
        match &self.state {
            ConnectionState::Active(input) => Some(input),
            ConnectionState::Stopping { .. } => None,
        }
    }
}

const DISCONNECTED_STATUS: &str = "Disconnected from the console. The VM was left running.";
const INPUT_FAILED_STATUS: &str = "The console stopped accepting input. Reconnect to continue.";

#[derive(Clone, Debug)]
enum Message {
    Connect,
    Disconnect,
    Event(u64, console::Event),
    Finished(u64, Result<(), Arc<anyhow::Error>>),
    Input(Input),
    Close,
    StopTimeout(u64),
}

impl Viewer {
    fn new(address: SocketAddr) -> (Self, Task<Message>) {
        let mut viewer = Self {
            address,
            status: String::new(),
            connection: None,
            generation: 0,
            desktop: None,
            exiting: false,
        };
        let task = viewer.connect();
        (viewer, task)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Connect if self.connection.is_none() => return self.connect(),
            Message::Event(generation, event)
                if generation == self.generation
                    && self
                        .connection
                        .as_ref()
                        .is_some_and(|connection| connection.input().is_some()) =>
            {
                match event {
                    console::Event::Connected => {
                        self.status = "Connected. Waiting for the console display…".into();
                    }
                    console::Event::Frame(frame) => {
                        self.desktop = Some((
                            image::Handle::from_rgba(
                                u32::from(frame.width),
                                u32::from(frame.height),
                                frame.rgba,
                            ),
                            frame.width,
                            frame.height,
                        ));
                    }
                }
            }
            Message::Finished(generation, result)
                if generation == self.generation && self.connection.is_some() =>
            {
                return self.finish(result);
            }
            Message::Input(input) => {
                if let Some(input_channel) = self.connection.as_ref().and_then(Connection::input)
                    && input_channel.try_send(input).is_err()
                {
                    return self.disconnect(INPUT_FAILED_STATUS);
                }
            }
            Message::Close => {
                self.exiting = true;
                return self.disconnect(DISCONNECTED_STATUS);
            }
            Message::Disconnect => return self.disconnect(DISCONNECTED_STATUS),
            Message::StopTimeout(generation)
                if generation == self.generation
                    && self
                        .connection
                        .as_ref()
                        .is_some_and(|connection| connection.input().is_none()) =>
            {
                return self.finish(Ok(()));
            }
            _ => {}
        }
        Task::none()
    }

    fn connect(&mut self) -> Task<Message> {
        let address = self.address;
        let (input, receiver) = mpsc::channel(256);
        self.generation += 1;
        let generation = self.generation;
        let stream = iced::stream::channel(1, async move |mut output| {
            let (events, mut updates) = mpsc::channel(1);
            let session = console::run(address, receiver, events);
            tokio::pin!(session);
            loop {
                tokio::select! {
                    result = &mut session => {
                        let _ = output.send(Message::Finished(generation, result.map_err(Arc::new))).await;
                        break;
                    }
                    Some(event) = updates.recv() => {
                        if output.send(Message::Event(generation, event)).await.is_err() { break; }
                    }
                }
            }
        });
        let (task, handle) = Task::run(stream, std::convert::identity).abortable();
        self.connection = Some(Connection {
            state: ConnectionState::Active(input),
            task: handle.abort_on_drop(),
        });
        self.desktop = None;
        self.status = "Connecting to the Windows console…".into();
        task
    }

    fn finish(&mut self, result: Result<(), Arc<anyhow::Error>>) -> Task<Message> {
        let Some(connection) = self.connection.take() else {
            return Task::none();
        };
        connection.task.abort();
        self.desktop = None;
        self.status = match connection.state {
            ConnectionState::Stopping { status } => status,
            ConnectionState::Active(_) => match result {
                Err(error) => format!("{error:#}"),
                Ok(()) => DISCONNECTED_STATUS.into(),
            },
        };
        if self.exiting {
            iced::exit()
        } else {
            Task::none()
        }
    }

    fn disconnect(&mut self, status: &str) -> Task<Message> {
        let Some(connection) = &mut self.connection else {
            return if self.exiting {
                iced::exit()
            } else {
                Task::none()
            };
        };
        if connection.input().is_none() {
            return Task::none();
        }
        connection.state = ConnectionState::Stopping {
            status: status.into(),
        };
        self.desktop = None;
        self.status = "Disconnecting…".into();
        let generation = self.generation;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_secs(3)).await;
                generation
            },
            Message::StopTimeout,
        )
    }

    fn subscription(_: &Self) -> Subscription<Message> {
        iced::window::close_requests().map(|_| Message::Close)
    }

    fn view(&self) -> Element<'_, Message> {
        if let Some((handle, width, height)) = &self.desktop {
            let toolbar = row![
                text("Windows console").size(20),
                text(format!("{width} × {height}")).size(14),
                iced::widget::space::horizontal(),
                button("Disconnect").on_press(Message::Disconnect),
            ]
            .spacing(16)
            .padding(12);
            return column![toolbar,
                Element::new(desktop::Desktop::new(handle.clone(), *width, *height)).map(Message::Input),
                text("Click the console to control it. Ctrl+Alt+G releases input. Closing this window leaves the VM running.").size(13),
            ].spacing(8).padding(8).into();
        }
        let action = if self.connection.is_some() {
            button("Cancel").on_press(Message::Disconnect)
        } else {
            button("Reconnect").on_press(Message::Connect)
        };
        container(column![
            text("Windows console").size(30),
            text(&self.status),
            text(format!("Console at {}", self.address)).size(14),
            action.padding([10, 24]),
            text("This is the same display as the browser viewer. Start the VM with winvm-rs up if it is stopped.").size(14),
        ].spacing(20).max_width(560))
            .padding(32).center_x(Fill).center_y(Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use winvm_infra::console::Operation;

    use super::*;

    fn connected_viewer() -> (Viewer, mpsc::Receiver<Input>, iced::task::Handle) {
        let (input, receiver) = mpsc::channel(1);
        let (_, handle) = Task::<Message>::none().abortable();
        let viewer = Viewer {
            address: (Ipv4Addr::LOCALHOST, 0).into(),
            status: "Connected".into(),
            connection: Some(Connection {
                state: ConnectionState::Active(input),
                task: handle.clone().abort_on_drop(),
            }),
            generation: 2,
            desktop: None,
            exiting: false,
        };
        (viewer, receiver, handle)
    }

    #[tokio::test]
    async fn full_input_queue_drains_before_disconnect_and_preserves_the_reason() {
        let (mut viewer, mut input, handle) = connected_viewer();
        let _ = viewer.update(Message::Input(Input::Operations(vec![
            Operation::KeyPressed(0x61),
        ])));
        let _ = viewer.update(Message::Input(Input::Operations(vec![
            Operation::KeyReleased(0x61),
        ])));
        assert!(!handle.is_aborted());
        assert!(viewer.connection.is_some());
        assert!(matches!(input.recv().await, Some(Input::Operations(_))));
        assert!(input.recv().await.is_none());

        let _ = viewer.update(Message::Disconnect);
        let _ = viewer.update(Message::Finished(1, Ok(())));
        let _ = viewer.update(Message::Event(2, console::Event::Connected));
        assert_eq!(viewer.status, "Disconnecting…");
        assert!(!handle.is_aborted());

        let _ = viewer.update(Message::Finished(2, Ok(())));
        assert!(handle.is_aborted());
        assert!(viewer.connection.is_none());
        assert_eq!(viewer.status, INPUT_FAILED_STATUS);
    }

    #[tokio::test]
    async fn closing_waits_for_disconnect_and_ignores_stale_timeouts() {
        let (mut viewer, mut input, handle) = connected_viewer();
        let _ = viewer.update(Message::StopTimeout(2));
        assert!(!handle.is_aborted());

        let _ = viewer.update(Message::Close);
        assert!(viewer.exiting);
        assert!(input.recv().await.is_none());
        assert!(!handle.is_aborted());

        let _ = viewer.update(Message::StopTimeout(1));
        assert!(viewer.connection.is_some());
        let _ = viewer.update(Message::StopTimeout(2));
        assert!(handle.is_aborted());
        assert!(viewer.connection.is_none());
        assert_eq!(viewer.status, DISCONNECTED_STATUS);
    }
}
