use super::VmStatus;
use crate::{
    error::Error,
    guest::{GuestClient, wait_for_guest},
};

#[cqrsy::command]
pub fn execute(_: (), client: &impl GuestClient) -> Result<VmStatus, Error> {
    client.start()?;
    wait_for_guest::execute(false, client)?;
    client.status()
}
