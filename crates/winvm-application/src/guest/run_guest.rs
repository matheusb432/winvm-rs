use std::time::Duration;

use super::{
    GuestClient, JobId, JobOutput, LOG_BYTES_MAX,
    request::{GuestAction, GuestRequest},
    wait_for_guest,
    wait_for_job::{self, WaitForJob},
};
use crate::error::Error;

pub struct RunGuest {
    pub guest: GuestRequest,
    pub detach: bool,
}

pub enum RunGuestOk {
    Submitted(JobId),
    Finished(JobOutput),
}

#[cqrsy::command]
/// Reports the submitted job ID before waiting for its result or collecting a transfer.
pub fn execute(
    request: &RunGuest,
    client: &impl GuestClient,
    submitted: &mut impl FnMut(&JobId),
) -> Result<RunGuestOk, Error> {
    preflight(&request.guest)?;
    client.start()?;
    wait_for_guest::execute(request.guest.elevated(), client)?;
    let id = client.submit(&request.guest)?;
    submitted(&id);
    if request.detach {
        return Ok(RunGuestOk::Submitted(id));
    }
    let result = wait_for_job::execute(
        &WaitForJob {
            id,
            timeout: Duration::from_secs(request.guest.timeout_seconds().into_inner())
                + Duration::from_secs(30),
        },
        client,
    )?;
    if result.succeeded() {
        client.finish_transfer(&result.id, &request.guest)?;
    }
    let logs = client.logs(&result.id, LOG_BYTES_MAX)?;
    Ok(RunGuestOk::Finished(JobOutput { job: result, logs }))
}

fn preflight(request: &GuestRequest) -> Result<(), Error> {
    match request.action() {
        GuestAction::Script { path, .. } if !path.is_file() => {
            Err(Error::NotFound(path.display().to_string()))
        }
        GuestAction::Send { source, .. } if !source.exists() => {
            Err(Error::NotFound(source.display().to_string()))
        }
        GuestAction::Get {
            destination,
            replace: false,
            ..
        } if destination.exists() => Err(Error::InvalidRequest(format!(
            "{} already exists; use --force to replace it",
            destination.display()
        ))),
        GuestAction::Screenshot { destination } if destination.exists() => Err(
            Error::InvalidRequest(format!("{} already exists", destination.display())),
        ),
        _ => Ok(()),
    }
}
