use super::{GuestClient, JobId, JobLogs, LOG_BYTES_MAX};
use crate::error::Error;

pub struct GetJobLogs {
    pub id: JobId,
    pub tail: u64,
}

#[cqrsy::query]
pub fn execute(request: &GetJobLogs, client: &impl GuestClient) -> Result<JobLogs, Error> {
    client.logs(&request.id, request.tail.min(LOG_BYTES_MAX))
}
