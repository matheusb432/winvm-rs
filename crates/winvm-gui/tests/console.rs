#[path = "support/console_server.rs"]
mod server;

use std::time::Duration;

use anyhow::{Context as _, Result};
use tokio::{sync::mpsc, time::timeout};
use winvm_infra::console::{self, Event, Frame, Input, MouseButton, Operation};

#[tokio::test]
async fn shared_console_pixels_resize_input_and_disconnect() -> Result<()> {
    timeout(Duration::from_secs(10), Box::pin(journey()))
        .await
        .context("console journey timed out")?
}

async fn journey() -> Result<()> {
    let mut server = server::start().await?;
    let (input, commands) = mpsc::channel(16);
    let (events, mut frames) = mpsc::channel(1);
    let client = Box::pin(console::run(server.address, commands, events));
    let journey = async {
        assert!(matches!(frames.recv().await, Some(Event::Connected)));
        assert_eq!(
            server.input.recv().await,
            Some(server::InputEvent::Shared(true))
        );
        let frame = next_frame(&mut frames, 640, 360).await?;
        assert_eq!(
            &frame.rgba[(90 * 640 + 160) * 4..][..4],
            &[220, 50, 70, 255]
        );
        assert_eq!(
            &frame.rgba[(270 * 640 + 480) * 4..][..4],
            &[240, 180, 40, 255]
        );
        exercise_input(&input, &mut server.input).await?;
        server.update.send(server::Update::Resize).await?;
        let frame = next_frame(&mut frames, 2, 1).await?;
        assert_eq!(&frame.rgba[..], &[255, 0, 0, 255, 0, 255, 0, 255]);
        input
            .send(Input::Operations(vec![
                Operation::KeyPressed(0x61),
                Operation::MouseButtonPressed(MouseButton::Right),
            ]))
            .await?;
        assert_eq!(
            server.input.recv().await,
            Some(server::InputEvent::Key {
                down: true,
                symbol: 0x61
            })
        );
        assert_eq!(
            server.input.recv().await,
            Some(server::InputEvent::Pointer {
                buttons: 4,
                x: 123,
                y: 45
            })
        );
        input.send(Input::Disconnect).await?;
        assert_eq!(
            server.input.recv().await,
            Some(server::InputEvent::Key {
                down: false,
                symbol: 0x61
            })
        );
        assert_eq!(
            server.input.recv().await,
            Some(server::InputEvent::Pointer {
                buttons: 0,
                x: 123,
                y: 45
            })
        );
        assert_eq!(server.input.recv().await, Some(server::InputEvent::Closed));
        Ok::<_, anyhow::Error>(())
    };
    let (client, journey) = tokio::join!(client, journey);
    journey?;
    client
}

async fn exercise_input(
    input: &mpsc::Sender<Input>,
    received: &mut mpsc::Receiver<server::InputEvent>,
) -> Result<()> {
    input
        .send(Input::Operations(vec![
            Operation::MouseMove { x: 123, y: 45 },
            Operation::MouseButtonPressed(MouseButton::Left),
            Operation::KeyPressed(0xffe4),
        ]))
        .await?;
    assert_eq!(
        received.recv().await,
        Some(server::InputEvent::Pointer {
            buttons: 0,
            x: 123,
            y: 45
        })
    );
    assert_eq!(
        received.recv().await,
        Some(server::InputEvent::Pointer {
            buttons: 1,
            x: 123,
            y: 45
        })
    );
    assert_eq!(
        received.recv().await,
        Some(server::InputEvent::Key {
            down: true,
            symbol: 0xffe4
        })
    );
    input.send(Input::ReleaseAll).await?;
    assert_eq!(
        received.recv().await,
        Some(server::InputEvent::Key {
            down: false,
            symbol: 0xffe4
        })
    );
    assert_eq!(
        received.recv().await,
        Some(server::InputEvent::Pointer {
            buttons: 0,
            x: 123,
            y: 45
        })
    );
    Ok(())
}

async fn next_frame(frames: &mut mpsc::Receiver<Event>, width: u16, height: u16) -> Result<Frame> {
    loop {
        if let Event::Frame(frame) = frames.recv().await.context("missing console frame")?
            && (frame.width, frame.height) == (width, height)
            && frame.rgba[frame.rgba.len() - 4..frame.rgba.len() - 1]
                .iter()
                .any(|component| *component != 0)
        {
            return Ok(frame);
        }
    }
}

#[tokio::test]
async fn invalid_rectangles_stop_the_connection() -> Result<()> {
    let server = server::start().await?;
    let (_input, commands) = mpsc::channel(1);
    let (events, mut frames) = mpsc::channel(1);
    let client = Box::pin(console::run(server.address, commands, events));
    let journey = async {
        next_frame(&mut frames, 640, 360).await?;
        server.update.send(server::Update::InvalidRectangle).await?;
        Ok::<_, anyhow::Error>(())
    };
    let (client, journey) = timeout(Duration::from_secs(10), async {
        tokio::join!(client, journey)
    })
    .await?;
    journey?;
    assert!(client.is_err());
    Ok(())
}
