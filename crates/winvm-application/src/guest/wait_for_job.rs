use std::{
    thread,
    time::{Duration, Instant},
};

use super::{GuestClient, JobId, JobInfo};
use crate::error::Error;

pub struct WaitForJob {
    pub id: JobId,
    pub timeout: Duration,
}

#[cqrsy::query]
pub fn execute(request: &WaitForJob, client: &impl GuestClient) -> Result<JobInfo, Error> {
    let deadline = Instant::now()
        .checked_add(request.timeout)
        .ok_or_else(|| Error::InvalidRequest("wait timeout is too large".into()))?;
    loop {
        let job = client.job(&request.id)?;
        if job.phase.is_finished() {
            return Ok(job);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::Busy(format!(
                "still waiting for job {}; inspect `jobs show {}` or cancel it with `jobs cancel {}`",
                request.id, request.id, request.id
            )));
        }
        thread::sleep(remaining.min(Duration::from_millis(200)));
    }
}
