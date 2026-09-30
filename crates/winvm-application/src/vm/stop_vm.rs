use super::{VmClient, VmStatus};
use crate::error::Error;

#[cqrsy::command]
pub fn execute(_: (), client: &impl VmClient) -> Result<VmStatus, Error> {
    client.stop()?;
    client.status()
}
