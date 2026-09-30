use super::{GuestClient, JobId, JobInfo};
use crate::error::Error;

#[cqrsy::query]
pub fn execute(id: &JobId, client: &impl GuestClient) -> Result<JobInfo, Error> {
    client.job(id)
}
