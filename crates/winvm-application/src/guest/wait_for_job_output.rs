use super::{
    GuestClient, JobOutput, LOG_BYTES_MAX,
    wait_for_job::{self, WaitForJob},
};
use crate::error::Error;

#[cqrsy::query]
pub fn execute(request: &WaitForJob, client: &impl GuestClient) -> Result<JobOutput, Error> {
    let job = wait_for_job::execute(request, client)?;
    let logs = client.logs(&job.id, LOG_BYTES_MAX)?;
    Ok(JobOutput { job, logs })
}
