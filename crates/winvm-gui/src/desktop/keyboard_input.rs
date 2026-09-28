use std::collections::HashMap;

use iced::keyboard::{
    Event, Key, Location,
    key::{Named, Physical},
};
use winvm_infra::console::Operation;
use xkeysym::{Keysym, key};

pub(super) fn operation(event: &Event, pressed: &mut HashMap<Physical, u32>) -> Option<Operation> {
    match event {
        Event::KeyPressed {
            physical_key,
            modified_key,
            location,
            ..
        } => keysym(&modified_key.as_ref(), *location)
            .map(|symbol| Operation::KeyPressed(*pressed.entry(*physical_key).or_insert(symbol))),
        Event::KeyReleased { physical_key, .. } => {
            pressed.remove(physical_key).map(Operation::KeyReleased)
        }
        Event::ModifiersChanged(_) => None,
    }
}

fn keysym(value: &Key<&str>, location: Location) -> Option<u32> {
    let value = match value {
        Key::Character(text) => {
            let mut characters = text.chars();
            let character = characters.next()?;
            return characters
                .next()
                .is_none()
                .then(|| Keysym::from_char(character).raw());
        }
        Key::Named(value) => value,
        Key::Unidentified => return None,
    };
    Some(match value {
        Named::Shift => {
            if location == Location::Right {
                key::Shift_R
            } else {
                key::Shift_L
            }
        }
        Named::Control => {
            if location == Location::Right {
                key::Control_R
            } else {
                key::Control_L
            }
        }
        Named::Alt => {
            if location == Location::Right {
                key::Alt_R
            } else {
                key::Alt_L
            }
        }
        Named::Super | Named::Meta => {
            if location == Location::Right {
                key::Super_R
            } else {
                key::Super_L
            }
        }
        Named::AltGraph => key::ISO_Level3_Shift,
        Named::Enter => {
            if location == Location::Numpad {
                key::KP_Enter
            } else {
                key::Return
            }
        }
        Named::Backspace => key::BackSpace,
        Named::Tab => key::Tab,
        Named::Space => key::space,
        Named::Escape => key::Escape,
        Named::Delete => key::Delete,
        Named::Insert => key::Insert,
        Named::Home => key::Home,
        Named::End => key::End,
        Named::PageUp => key::Page_Up,
        Named::PageDown => key::Page_Down,
        Named::ArrowLeft => key::Left,
        Named::ArrowRight => key::Right,
        Named::ArrowUp => key::Up,
        Named::ArrowDown => key::Down,
        Named::CapsLock => key::Caps_Lock,
        Named::NumLock => key::Num_Lock,
        Named::ScrollLock => key::Scroll_Lock,
        Named::PrintScreen => key::Print,
        Named::Pause => key::Pause,
        Named::ContextMenu => key::Menu,
        Named::F1 => key::F1,
        Named::F2 => key::F2,
        Named::F3 => key::F3,
        Named::F4 => key::F4,
        Named::F5 => key::F5,
        Named::F6 => key::F6,
        Named::F7 => key::F7,
        Named::F8 => key::F8,
        Named::F9 => key::F9,
        Named::F10 => key::F10,
        Named::F11 => key::F11,
        Named::F12 => key::F12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use iced::keyboard::{Modifiers, key::Code};

    use super::*;

    #[test]
    fn shifted_symbol_is_preserved_until_physical_key_release() {
        let mut pressed = HashMap::new();
        let physical_key = Physical::Code(Code::KeyA);
        let event = Event::KeyPressed {
            key: Key::Character("a".into()),
            modified_key: Key::Character("A".into()),
            physical_key,
            location: Location::Standard,
            modifiers: Modifiers::SHIFT,
            text: Some("A".into()),
            repeat: false,
        };
        assert!(matches!(
            operation(&event, &mut pressed),
            Some(Operation::KeyPressed(0x41))
        ));
        let event = Event::KeyReleased {
            key: Key::Character("a".into()),
            modified_key: Key::Character("a".into()),
            physical_key,
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        };
        assert!(matches!(
            operation(&event, &mut pressed),
            Some(Operation::KeyReleased(0x41))
        ));
        assert!(operation(&event, &mut pressed).is_none());
    }
}
