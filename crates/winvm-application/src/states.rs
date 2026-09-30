use std::path::PathBuf;

use nutype::nutype;
use serde::Serialize;

use crate::error::Error;

pub mod change_state;
pub mod list_states;

#[nutype(
    validate(predicate = |s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')),
    derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, AsRef, Display, FromStr, Serialize, Deserialize)
)]
pub struct StateName(String);

#[derive(Debug, Clone, Serialize)]
pub struct StateInfo {
    pub name: StateName,
    pub selected: bool,
    pub installed: bool,
    pub storage: PathBuf,
}

pub trait StateStore {
    fn states(&self) -> Result<Vec<StateInfo>, Error>;
    /// Apply the change under the same lock used by VM startup and shutdown.
    fn change(&self, change: change_state::ChangeState) -> Result<(), Error>;
}
