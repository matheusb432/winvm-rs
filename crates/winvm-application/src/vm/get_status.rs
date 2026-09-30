use super::{VmClient, VmStatus};
use crate::error::Error;

#[cqrsy::query]
pub fn execute(_: (), client: &impl VmClient) -> Result<VmStatus, Error> {
    client.status()
}
