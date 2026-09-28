use std::collections::BTreeSet;

use vnc::X11Event;

#[derive(Clone, Debug)]
pub enum Input {
    Operations(Vec<Operation>),
    ReleaseAll,
    Disconnect,
}

#[derive(Clone, Copy, Debug)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

impl MouseButton {
    const fn mask(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Middle => 2,
            Self::Right => 4,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Operation {
    KeyPressed(u32),
    KeyReleased(u32),
    MouseMove { x: u16, y: u16 },
    MouseButtonPressed(MouseButton),
    MouseButtonReleased(MouseButton),
    Scroll { horizontal: i16, vertical: i16 },
}

#[derive(Default)]
pub(super) struct HeldInput {
    keys: BTreeSet<u32>,
    buttons: u8,
    x: u16,
    y: u16,
}

impl HeldInput {
    pub(super) fn release_packet(&mut self) -> Vec<u8> {
        let mut packet = Vec::new();
        for key in std::mem::take(&mut self.keys) {
            packet.extend_from_slice(&[4, 0, 0, 0]);
            packet.extend_from_slice(&key.to_be_bytes());
        }
        if self.buttons != 0 {
            self.buttons = 0;
            packet.extend_from_slice(&[5, 0]);
            packet.extend_from_slice(&self.x.to_be_bytes());
            packet.extend_from_slice(&self.y.to_be_bytes());
        }
        packet
    }

    pub(super) fn apply(&mut self, input: Input) -> Vec<X11Event> {
        let Input::Operations(operations) = input else {
            return self.release_all();
        };
        let mut events = Vec::new();
        for operation in operations {
            match operation {
                Operation::KeyPressed(key) => {
                    self.keys.insert(key);
                    events.push(X11Event::KeyEvent((key, true).into()));
                }
                Operation::KeyReleased(key) if self.keys.remove(&key) => {
                    events.push(X11Event::KeyEvent((key, false).into()));
                }
                Operation::KeyReleased(_) => {}
                Operation::MouseMove { x, y } => {
                    self.x = x;
                    self.y = y;
                    events.push(self.pointer(self.buttons));
                }
                Operation::MouseButtonPressed(button) => {
                    self.buttons |= button.mask();
                    events.push(self.pointer(self.buttons));
                }
                Operation::MouseButtonReleased(button) => {
                    self.buttons &= !button.mask();
                    events.push(self.pointer(self.buttons));
                }
                Operation::Scroll {
                    horizontal,
                    vertical,
                } => events.extend(self.scroll(horizontal, vertical)),
            }
        }
        events
    }

    fn pointer(&self, buttons: u8) -> X11Event {
        X11Event::PointerEvent((self.x, self.y, buttons).into())
    }

    fn scroll(&self, horizontal: i16, vertical: i16) -> Vec<X11Event> {
        let mut events = Vec::new();
        for (amount, negative, positive) in [(horizontal, 32, 64), (vertical, 16, 8)] {
            let bit = if amount < 0 { negative } else { positive };
            for _ in 0..amount.unsigned_abs().min(16) {
                events.push(self.pointer(self.buttons | bit));
                events.push(self.pointer(self.buttons));
            }
        }
        events
    }

    fn release_all(&mut self) -> Vec<X11Event> {
        let mut events: Vec<_> = std::mem::take(&mut self.keys)
            .into_iter()
            .map(|key| X11Event::KeyEvent((key, false).into()))
            .collect();
        if self.buttons != 0 {
            self.buttons = 0;
            events.push(self.pointer(0));
        }
        events
    }
}
