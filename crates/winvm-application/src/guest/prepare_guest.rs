use super::GuestClient;
use crate::error::Error;

#[cqrsy::command]
pub fn execute(_: (), client: &impl GuestClient) -> Result<String, Error> {
    client.prepare_guest()
}
