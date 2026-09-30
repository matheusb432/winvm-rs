use super::{StateInfo, StateStore};
use crate::error::Error;

#[cqrsy::query]
pub fn execute(_: (), store: &impl StateStore) -> Result<Vec<StateInfo>, Error> {
    store.states()
}
