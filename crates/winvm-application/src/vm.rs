use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use nutype::nutype;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod manage_states;
pub mod run_guest;
pub mod ui;

#[nutype(
    validate(predicate = |s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')),
    derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, AsRef, Display, FromStr, Serialize, Deserialize)
)]
pub struct StateName(String);

#[nutype(
    validate(predicate = |s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))),
    derive(Debug, Clone, PartialEq, Eq, AsRef, Display, FromStr, Serialize, Deserialize)
)]
pub struct JobId(String);

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    InvalidRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Busy(String),
    #[error(transparent)]
    Backend(Box<dyn std::error::Error + Send + Sync>),
    #[error(
        "guest control did not become ready within {0}s; open the desktop or inspect docker logs for installation progress"
    )]
    ReadinessTimeout(u64),
}

#[derive(Debug, Clone, Serialize)]
pub struct StateInfo {
    pub name: StateName,
    pub selected: bool,
    pub installed: bool,
    pub storage: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerState {
    Absent,
    Stopped,
    Running,
}

#[derive(Debug, Serialize)]
pub struct VmStatus {
    pub state: Option<StateName>,
    pub power: PowerState,
    pub guest_ready: bool,
    pub viewer: String,
}

#[derive(Debug, Clone)]
pub struct Exec {
    pub program: String,
    pub arguments: Vec<String>,
    pub cwd: Option<String>,
    pub environment: BTreeMap<String, String>,
    pub desktop: bool,
}

#[derive(Debug, Clone)]
pub enum GuestAction {
    Ui(ui::UiAction),
    Exec(Exec),
    Script {
        path: PathBuf,
        arguments: Vec<String>,
    },
    Send {
        source: PathBuf,
        destination: String,
        replace: bool,
    },
    Get {
        source: String,
        destination: PathBuf,
        replace: bool,
    },
    Screenshot {
        destination: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct GuestRequest {
    pub action: GuestAction,
    pub elevated: bool,
    pub timeout: Duration,
}

impl GuestRequest {
    pub fn validate(&self) -> Result<(), Error> {
        if self.timeout.is_zero() || self.timeout.as_secs() > 604_800 {
            return Err(Error::InvalidRequest(
                "timeout must be between 1 and 604800 seconds".into(),
            ));
        }
        match &self.action {
            GuestAction::Ui(_) => {
                if self.elevated {
                    return Err(Error::InvalidRequest(
                        "UI operations require the signed-in standard user".into(),
                    ));
                }
            }
            GuestAction::Exec(exec) => {
                if exec.program.is_empty()
                    || exec.program.contains('\0')
                    || exec.arguments.iter().any(|arg| arg.contains('\0'))
                    || exec
                        .cwd
                        .as_ref()
                        .is_some_and(|cwd| cwd.is_empty() || cwd.contains('\0'))
                    || exec.environment.iter().any(|(key, value)| {
                        key.is_empty() || key.contains(['=', '\0']) || value.contains('\0')
                    })
                {
                    return Err(Error::InvalidRequest(
                        "command, directory, and environment must contain valid Windows strings"
                            .into(),
                    ));
                }
            }
            GuestAction::Script { path, arguments } => {
                if !path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat")
                }) {
                    return Err(Error::InvalidRequest(
                        "scripts must be .cmd or .bat files".into(),
                    ));
                }
                if arguments.iter().any(|arg| {
                    arg.contains([
                        '&', '|', '<', '>', '^', '(', ')', '%', '!', '"', '\r', '\n', '\0',
                    ])
                }) {
                    return Err(Error::InvalidRequest("batch script arguments cannot contain shell metacharacters; put shell expressions in the script itself".into()));
                }
                if !path.is_file() {
                    return Err(Error::NotFound(path.display().to_string()));
                }
            }
            GuestAction::Send {
                source: path,
                destination,
                ..
            } => {
                if destination.trim().is_empty() || destination.contains('\0') {
                    return Err(Error::InvalidRequest(
                        "guest destination cannot be empty or contain NUL".into(),
                    ));
                }
                if !path.exists() {
                    return Err(Error::NotFound(path.display().to_string()));
                }
            }
            GuestAction::Get {
                source,
                destination,
                replace,
            } => {
                if source.trim().is_empty() || source.contains('\0') {
                    return Err(Error::InvalidRequest(
                        "guest source cannot be empty or contain NUL".into(),
                    ));
                }
                if destination.exists() && !replace {
                    return Err(Error::InvalidRequest(format!(
                        "{} already exists; use --force to replace it",
                        destination.display()
                    )));
                }
            }
            GuestAction::Screenshot { destination } => {
                if destination.exists() {
                    return Err(Error::InvalidRequest(format!(
                        "{} already exists",
                        destination.display()
                    )));
                }
                if self.elevated {
                    return Err(Error::InvalidRequest(
                        "screenshots require the signed-in standard user".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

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

pub trait VmClient {
    fn status(&self) -> Result<VmStatus, Error>;
    fn start(&self) -> Result<(), Error>;
    fn stop(&self) -> Result<(), Error>;
    fn guest_ready(&self, elevated: bool) -> Result<bool, Error>;
    fn readiness_timeout(&self) -> Duration;
    fn submit(&self, request: &GuestRequest) -> Result<JobId, Error>;
    fn job(&self, id: &JobId) -> Result<JobInfo, Error>;
    fn cancel(&self, id: &JobId) -> Result<(), Error>;
    fn finish_transfer(&self, id: &JobId, request: &GuestRequest) -> Result<(), Error>;
}
