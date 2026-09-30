use std::time::Duration;

use nutype::nutype;
use serde::{Deserialize, Serialize};

use crate::{error::Error, vm::VmClient};

pub mod cancel_job;
pub mod get_job;
pub mod get_job_logs;
pub mod list_jobs;
pub mod prepare_guest;
pub mod request;
pub mod run_guest;
pub mod ui;
pub mod wait_for_guest;
pub mod wait_for_job;
pub mod wait_for_job_output;

use request::GuestRequest;

const LOG_BYTES_MAX: u64 = 64 * 1024 * 1024;

#[nutype(
    validate(predicate = |s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))),
    derive(Debug, Clone, PartialEq, Eq, AsRef, Display, FromStr, Serialize, Deserialize)
)]
pub struct JobId(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    Queued,
    Running,
    Exited,
    TimedOut,
    Cancelled,
    Interrupted,
    Failed,
}

impl JobPhase {
    #[must_use]
    pub const fn is_finished(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: JobId,
    pub phase: JobPhase,
    pub exit_code: Option<i32>,
    pub pid: Option<u32>,
    pub user: Option<String>,
    pub elevated: bool,
    pub error: Option<String>,
}

impl JobInfo {
    #[must_use]
    pub fn succeeded(&self) -> bool {
        self.phase == JobPhase::Exited && self.exit_code == Some(0)
    }
}

#[derive(Debug, Serialize)]
pub struct JobLogs {
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct JobOutput {
    pub job: JobInfo,
    pub logs: JobLogs,
}

pub trait GuestClient: VmClient {
    fn guest_ready(&self, elevated: bool) -> Result<bool, Error>;
    fn readiness_timeout(&self) -> Duration;
    fn submit(&self, request: &GuestRequest) -> Result<JobId, Error>;
    fn job(&self, id: &JobId) -> Result<JobInfo, Error>;
    fn jobs(&self) -> Result<Vec<JobInfo>, Error>;
    fn logs(&self, id: &JobId, tail: u64) -> Result<JobLogs, Error>;
    fn cancel(&self, id: &JobId) -> Result<(), Error>;
    fn finish_transfer(&self, id: &JobId, request: &GuestRequest) -> Result<(), Error>;
    fn prepare_guest(&self) -> Result<String, Error>;
}
