use std::path::PathBuf;

use cqrsy::command;

use super::{Error, StateName};

#[derive(Debug)]
pub enum StateSource {
    Fresh,
    Clone(StateName),
    Import(PathBuf),
}

#[derive(Debug)]
pub enum ChangeState {
    Create {
        name: StateName,
        source: StateSource,
    },
    Use(StateName),
    Reset {
        name: StateName,
        source: StateSource,
    },
    Remove(StateName),
}

pub trait StateStore {
    /// Apply the change under the same lock used by VM startup and shutdown.
    fn change(&self, change: ChangeState) -> Result<(), Error>;
}

#[command]
pub fn execute(change: ChangeState, store: &impl StateStore) -> Result<(), Error> {
    if let ChangeState::Create {
        name,
        source: StateSource::Clone(source),
    }
    | ChangeState::Reset {
        name,
        source: StateSource::Clone(source),
    } = &change
        && name == source
    {
        return Err(Error::InvalidRequest(
            "source and destination states must differ".into(),
        ));
    }
    store.change(change)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::vm::manage_states;

    struct RecordingStore(Cell<bool>);
    impl StateStore for RecordingStore {
        fn change(&self, _: ChangeState) -> Result<(), Error> {
            self.0.set(true);
            Ok(())
        }
    }

    #[test]
    fn reset_from_itself_is_rejected_before_storage_effects() {
        let store = RecordingStore(Cell::new(false));
        let name = StateName::try_new("prepared".to_owned()).unwrap();
        let result = manage_states::execute(
            ChangeState::Reset {
                name: name.clone(),
                source: StateSource::Clone(name),
            },
            &store,
        );
        assert!(matches!(result, Err(Error::InvalidRequest(_))));
        assert!(!store.0.get());
    }

    #[test]
    fn state_names_cannot_escape_the_state_directory() {
        for name in ["", ".", "..", "a/b", "a\\b", "UPPER", "a:b", "a b"] {
            assert!(StateName::try_new(name.to_owned()).is_err(), "{name:?}");
        }
        assert!(StateName::try_new("rust-ready_11".to_owned()).is_ok());
    }
}
