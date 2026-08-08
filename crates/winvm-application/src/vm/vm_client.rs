use std::{
    fmt, io,
    path::{Path, PathBuf},
    time::Duration,
};

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseArtifact {
    path: PathBuf,
    file_name: String,
}

impl ReleaseArtifact {
    pub(super) fn new(path: PathBuf, file_name: String) -> Self {
        Self { path, file_name }
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmAcceleration {
    Available,
    Unavailable { path: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmContainerState {
    NotCreated,
    Running,
    Stopped,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmStorageObservation {
    storage_directory: PathBuf,
    storage_exists: bool,
    golden_exists: bool,
}

impl VmStorageObservation {
    #[must_use]
    pub fn new(storage_directory: PathBuf, storage_exists: bool, golden_exists: bool) -> Self {
        Self {
            storage_directory,
            storage_exists,
            golden_exists,
        }
    }

    #[must_use]
    pub fn storage_directory(&self) -> &Path {
        &self.storage_directory
    }

    #[must_use]
    pub const fn storage_exists(&self) -> bool {
        self.storage_exists
    }

    #[must_use]
    pub const fn golden_exists(&self) -> bool {
        self.golden_exists
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestTestResult {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

impl GuestTestResult {
    #[must_use]
    pub fn new(exit_code: i32, stdout: String, stderr: String) -> Self {
        Self {
            exit_code,
            stdout,
            stderr,
        }
    }

    #[must_use]
    pub fn into_parts(self) -> (i32, String, String) {
        (self.exit_code, self.stdout, self.stderr)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerUrl(String);

impl ViewerUrl {
    #[must_use]
    pub fn localhost(port: u16) -> Self {
        Self(format!("http://localhost:{port}"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ViewerUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub trait VmClient: Send + Sync + 'static {
    fn acceleration(&self) -> VmAcceleration;

    fn inspect(&self) -> Result<VmContainerState, VmClientError>;

    fn guest_is_ready(&self) -> bool;

    fn provision(&self) -> Result<(), VmClientError>;

    fn start(&self) -> Result<(), VmClientError>;

    fn stop(&self) -> Result<(), VmClientError>;

    fn configured_shared_directory(&self) -> &Path;

    fn discover_shared_directory(&self) -> Result<Option<PathBuf>, VmClientError>;

    fn storage_observation(&self) -> VmStorageObservation;

    fn seed_golden_storage(&self) -> Result<(), VmClientError>;

    fn restore_golden_storage(&self) -> Result<(), VmClientError>;

    fn stage_release_artifact(&self, artifact: &ReleaseArtifact) -> Result<(), VmClientError>;

    fn read_release_test_result(&self) -> Result<Option<GuestTestResult>, VmClientError>;

    fn readiness_timeout(&self) -> Duration;

    fn release_test_timeout(&self) -> Duration;

    fn viewer_url(&self) -> ViewerUrl;
}

#[derive(Debug, Error)]
pub enum VmClientError {
    #[error("backend tool not found on PATH: {tool}")]
    ToolUnavailable {
        tool: &'static str,
        #[source]
        source: io::Error,
    },

    #[error("backend command failed: {message}")]
    Command { message: String },

    #[error("failed to {action} {}: {source}", path.display())]
    FileSystem {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
