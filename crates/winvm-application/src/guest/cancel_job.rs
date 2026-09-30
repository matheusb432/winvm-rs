use super::{GuestClient, JobId};
use crate::error::Error;

#[cqrsy::command]
pub fn execute(id: &JobId, client: &impl GuestClient) -> Result<(), Error> {
    client.cancel(id)
}
