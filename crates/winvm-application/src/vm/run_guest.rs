use std::{
    thread,
    time::{Duration, Instant},
};

use cqrsy::command;

use super::{Error, GuestRequest, JobId, JobInfo, VmClient};

#[command]
pub fn execute(request: &GuestRequest, client: &impl VmClient) -> Result<JobId, Error> {
    request.validate()?;
    client.start()?;
    wait_until_ready(client, request.elevated)?;
    client.submit(request)
}

pub fn wait_until_ready(client: &impl VmClient, elevated: bool) -> Result<(), Error> {
    let deadline = Instant::now() + client.readiness_timeout();
    loop {
        if client.guest_ready(elevated)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::ReadinessTimeout(
                client.readiness_timeout().as_secs(),
            ));
        }
        thread::sleep(Duration::from_millis(500));
    }
}

pub fn wait(id: &JobId, client: &impl VmClient, timeout: Duration) -> Result<JobInfo, Error> {
    let deadline = Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| Error::InvalidRequest("wait timeout is too large".into()))?;
    loop {
        let job = client.job(id)?;
        if job.phase.is_finished() {
            return Ok(job);
        }
        if Instant::now() >= deadline {
            return Err(Error::Busy(format!(
                "still waiting for job {id}; inspect `jobs show {id}` or cancel it with `jobs cancel {id}`"
            )));
        }
        thread::sleep(Duration::from_millis(200));
    }
}
