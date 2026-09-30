use super::{GuestClient, JobInfo};
use crate::error::Error;

#[cqrsy::query]
pub fn execute(_: (), client: &impl GuestClient) -> Result<Vec<JobInfo>, Error> {
    client.jobs()
}
