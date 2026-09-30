use serde::Serialize;

use crate::{error::Error, states::StateName};

pub mod get_status;
pub mod open_console;
pub mod start_vm;
pub mod stop_vm;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerState {
    Absent,
    Stopped,
    Running,
}

#[derive(Debug, Serialize)]
pub struct VmStatus {
    pub state: Option<StateName>,
    pub power: PowerState,
    pub guest_ready: bool,
    pub viewer: String,
}

pub trait VmClient {
    fn status(&self) -> Result<VmStatus, Error>;
    fn start(&self) -> Result<(), Error>;
    fn stop(&self) -> Result<(), Error>;
    fn viewer(&self) -> String;
}
