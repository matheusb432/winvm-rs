use std::collections::HashMap;

use iced::{
    Event, Length, Point, Rectangle, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget,
        image::{self, Renderer as _},
        layout, renderer,
        widget::{Tree, tree},
    },
    keyboard, mouse,
};
use winvm_infra::console::{Input, MouseButton, Operation};

mod keyboard_input;

pub(super) struct Desktop {
    handle: image::Handle,
    width: u16,
    height: u16,
}

#[derive(Default)]
struct Focus {
    active: bool,
    keys: HashMap<keyboard::key::Physical, u32>,
    scroll: (f32, f32),
}

impl Desktop {
    pub(super) const fn new(handle: image::Handle, width: u16, height: u16) -> Self {
        Self {
            handle,
            width,
            height,
        }
    }

    fn bounds(&self, bounds: Rectangle) -> Rectangle {
        let scale =
            (bounds.width / f32::from(self.width)).min(bounds.height / f32::from(self.height));
        let width = f32::from(self.width) * scale;
        let height = f32::from(self.height) * scale;
        Rectangle {
            x: bounds.x + (bounds.width - width) / 2.0,
            y: bounds.y + (bounds.height - height) / 2.0,
            width,
            height,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "coordinates are clamped to the u16 desktop dimensions"
    )]
    fn position(&self, point: Point, bounds: Rectangle) -> Operation {
        Operation::MouseMove {
            x: ((point.x - bounds.x) / bounds.width * f32::from(self.width))
                .clamp(0.0, f32::from(self.width - 1)) as u16,
            y: ((point.y - bounds.y) / bounds.height * f32::from(self.height))
                .clamp(0.0, f32::from(self.height - 1)) as u16,
        }
    }
}

impl Widget<Input, Theme, iced::Renderer> for Desktop {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _: &mut Tree,
        _: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Focus::default())
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut iced::Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        renderer.draw_image(
            image::Image::new(self.handle.clone()),
            self.bounds(layout.bounds()),
            layout.bounds(),
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Input>,
        _: &Rectangle,
    ) {
        let focus = tree.state.downcast_mut::<Focus>();
        let bounds = self.bounds(layout.bounds());
        let point = cursor.position().filter(|point| bounds.contains(*point));
        let release_shortcut = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyG), modifiers, .. }) if modifiers.control() && modifiers.alt());
        if matches!(event, Event::Window(iced::window::Event::Unfocused))
            || release_shortcut
            || matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)) if point.is_none())
        {
            if focus.active {
                focus.active = false;
                focus.keys.clear();
                shell.publish(Input::ReleaseAll);
            }
            if release_shortcut {
                shell.capture_event();
            }
            return;
        }
        let mut operations = Vec::new();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) if point.is_some() => {
                focus.active = true;
                if let (Some(point), Some(button)) = (point, mouse_button(*button)) {
                    operations.push(self.position(point, bounds));
                    operations.push(Operation::MouseButtonPressed(button));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(button)) if focus.active => {
                if let Some(button) = mouse_button(*button) {
                    operations.push(Operation::MouseButtonReleased(button));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if focus.active => {
                operations.push(self.position(*position, bounds));
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if focus.active && point.is_some() =>
            {
                operations.extend(wheel_operations(*delta, &mut focus.scroll));
            }
            Event::Keyboard(event) if focus.active => {
                operations.extend(keyboard_input::operation(event, &mut focus.keys));
            }
            _ => {}
        }
        if !operations.is_empty() {
            shell.publish(Input::Operations(operations));
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(self.bounds(layout.bounds())) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }
}

fn wheel_operations(delta: mouse::ScrollDelta, pending: &mut (f32, f32)) -> Option<Operation> {
    let (x, y) = match delta {
        mouse::ScrollDelta::Lines { x, y } => (x, y),
        mouse::ScrollDelta::Pixels { x, y } => (x / 40.0, y / 40.0),
    };
    pending.0 = (pending.0 + x).clamp(-16.0, 16.0);
    pending.1 = (pending.1 + y).clamp(-16.0, 16.0);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "wheel steps are clamped to sixteen in either direction"
    )]
    let (horizontal, vertical) = (pending.0.trunc() as i16, pending.1.trunc() as i16);
    pending.0 -= f32::from(horizontal);
    pending.1 -= f32::from(vertical);
    (horizontal != 0 || vertical != 0).then_some(Operation::Scroll {
        horizontal,
        vertical,
    })
}

fn mouse_button(button: mouse::Button) -> Option<MouseButton> {
    match button {
        mouse::Button::Left => Some(MouseButton::Left),
        mouse::Button::Right => Some(MouseButton::Right),
        mouse::Button::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}
