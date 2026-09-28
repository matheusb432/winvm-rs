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
    input: mpsc::Sender<Input>,
    task: iced::task::Handle,
    stopping: bool,
}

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
                        .is_some_and(|connection| !connection.stopping) =>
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
                let stopping = self
                    .connection
                    .take()
                    .is_some_and(|connection| connection.stopping);
                self.desktop = None;
                self.status = match result {
                    Err(error) if !stopping => format!("{error:#}"),
                    _ => "Disconnected from the console. The VM was left running.".into(),
                };
                if self.exiting {
                    return iced::exit();
                }
            }
            Message::Input(input) => {
                if let Some(connection) = &self.connection
                    && !connection.stopping
                    && connection.input.try_send(input).is_err()
                {
                    connection.task.abort();
                    self.connection = None;
                    self.desktop = None;
                    self.status =
                        "The console stopped accepting input. Reconnect to continue.".into();
                }
            }
            Message::Close => {
                self.exiting = true;
                return self.disconnect();
            }
            Message::Disconnect => return self.disconnect(),
            Message::StopTimeout(generation)
                if generation == self.generation
                    && self
                        .connection
                        .as_ref()
                        .is_some_and(|connection| connection.stopping) =>
            {
                if let Some(connection) = self.connection.take() {
                    connection.task.abort();
                }
                self.status = "Disconnected from the console. The VM was left running.".into();
                if self.exiting {
                    return iced::exit();
                }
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
            input,
            task: handle.abort_on_drop(),
            stopping: false,
        });
        self.desktop = None;
        self.status = "Connecting to the Windows console…".into();
        task
    }

    fn disconnect(&mut self) -> Task<Message> {
        let Some(connection) = &mut self.connection else {
            return if self.exiting {
                iced::exit()
            } else {
                Task::none()
            };
        };
        connection.stopping = true;
        self.desktop = None;
        let _ = connection.input.try_send(Input::Disconnect);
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
