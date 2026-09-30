use super::VmClient;
use crate::error::Error;

#[cqrsy::command]
pub fn execute(_: (), client: &impl VmClient) -> Result<String, Error> {
    client.start()?;
    Ok(client.viewer())
}
