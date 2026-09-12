use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use thiserror::Error;

use super::{
    VmStatus,
    get_vm_status::{self, GetVmStatus},
    vm_client::{ReleaseArtifact, VmAcceleration, VmClient, VmClientError, VmContainerState},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRelease {
    artifact: ReleaseArtifact,
}

impl TestRelease {
    pub fn try_new(path: PathBuf) -> Result<Self, TestReleaseError> {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return Err(TestReleaseError::ArtifactNameInvalid {
                path,
                reason: "artifact path must end in a UTF-8 file name".to_owned(),
            });
        };
        if file_name.bytes().any(|byte| {
            matches!(
                byte,
                b'\r' | b'\n' | b'"' | b'%' | b'!' | b'^' | b'&' | b'|' | b'<' | b'>'
            )
        }) {
            return Err(TestReleaseError::ArtifactNameInvalid {
                path,
                reason: "artifact name contains Windows command metacharacters".to_owned(),
            });
        }
        let file_name = file_name.to_owned();
        Ok(Self {
            artifact: ReleaseArtifact::new(path, file_name),
        })
    }

    #[must_use]
    pub fn into_artifact(self) -> ReleaseArtifact {
        self.artifact
    }
}

#[derive(Debug, Error)]
pub enum TestReleaseError {
    #[error("artifact not found: {}", path.display())]
    ArtifactNotFound { path: PathBuf },

    #[error("invalid artifact name for {}: {reason}", path.display())]
    ArtifactNameInvalid { path: PathBuf, reason: String },

    #[error("KVM acceleration unavailable: {} does not exist", path.display())]
    KvmUnavailable { path: PathBuf },

    #[error("no VM exists yet; run `winvm-rs create` first")]
    VmNotCreated,

    #[error(
        "storage directory {} does not exist; run `winvm-rs create` and finish Windows setup first",
        path.display()
    )]
    StorageNotReady { path: PathBuf },

    #[error("timed out: {message}")]
    Timeout { message: String },

    #[error("guest test failed: exit {exit_code}\nstdout:\n{stdout}\nstderr:\n{stderr}")]
    GuestFailed {
        exit_code: i32,
        stdout: String,
        stderr: String,
    },

    #[error(transparent)]
    Client(#[from] VmClientError),
}

#[cqrsy::command]
pub fn execute(request: TestRelease, client: &impl VmClient) -> Result<(), TestReleaseError> {
    let artifact = request.into_artifact();
    if !artifact.as_path().is_file() {
        return Err(TestReleaseError::ArtifactNotFound {
            path: artifact.as_path().to_path_buf(),
        });
    }
    if let VmAcceleration::Unavailable { path } = client.acceleration() {
        return Err(TestReleaseError::KvmUnavailable { path });
    }
    match client.inspect()? {
        VmContainerState::NotCreated => return Err(TestReleaseError::VmNotCreated),
        VmContainerState::Running => client.stop()?,
        VmContainerState::Stopped | VmContainerState::Unknown => {}
    }

    let storage = client.storage_observation();
    if !storage.golden_exists() {
        if !storage.storage_exists() {
            return Err(TestReleaseError::StorageNotReady {
                path: storage.storage_directory().to_path_buf(),
            });
        }
        client.seed_golden_storage()?;
    }
    client.restore_golden_storage()?;
    client.start()?;
    wait_until_ready(client)?;
    client.stage_release_artifact(&artifact)?;
    wait_for_release_test_result(client)
}

fn wait_until_ready(client: &impl VmClient) -> Result<(), TestReleaseError> {
    let timeout = client.readiness_timeout();
    let started_at = Instant::now();
    loop {
        if get_vm_status::execute(GetVmStatus, client)? == VmStatus::Running {
            return Ok(());
        }
        let elapsed = started_at.elapsed();
        if elapsed >= timeout {
            return Err(TestReleaseError::Timeout {
                message: format!(
                    "Windows guest did not become RDP-ready within {} seconds",
                    timeout.as_secs()
                ),
            });
        }
        thread::sleep(timeout.saturating_sub(elapsed).min(Duration::from_secs(2)));
    }
}

fn wait_for_release_test_result(client: &impl VmClient) -> Result<(), TestReleaseError> {
    let timeout = client.release_test_timeout();
    let started_at = Instant::now();
    loop {
        if let Some(result) = client.read_release_test_result()? {
            let (exit_code, stdout, stderr) = result.into_parts();
            return if exit_code == 0 {
                Ok(())
            } else {
                Err(TestReleaseError::GuestFailed {
                    exit_code,
                    stdout,
                    stderr,
                })
            };
        }
        let elapsed = started_at.elapsed();
        if elapsed >= timeout {
            return Err(TestReleaseError::Timeout {
                message: format!(
                    "guest test runner did not write exit-code.txt within {} seconds",
                    timeout.as_secs()
                ),
            });
        }
        thread::sleep(timeout.saturating_sub(elapsed).min(Duration::from_secs(1)));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;
    use crate::vm::{
        test_release,
        test_support::TestVmClient,
        vm_client::{GuestTestResult, VmStorageObservation},
    };

    #[test]
    fn release_artifact_rejects_batch_command_metacharacters() {
        let error = TestRelease::try_new(PathBuf::from("dist/app%PATH%.exe")).unwrap_err();

        assert!(matches!(
            error,
            TestReleaseError::ArtifactNameInvalid { .. }
        ));
    }

    #[test]
    fn release_test_owns_the_clean_vm_execution_sequence() {
        let directory = TempDir::new().unwrap();
        let artifact = directory.path().join("app.exe");
        fs::write(&artifact, "binary").unwrap();
        let client = TestVmClient::new(VmContainerState::Running)
            .with_guest_ready()
            .with_storage(
                VmStorageObservation::new(PathBuf::from("storage"), true, false),
                false,
            )
            .with_release_test_result(GuestTestResult::new(0, String::new(), String::new()));

        test_release::execute(TestRelease::try_new(artifact.clone()).unwrap(), &client).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Running);
        assert!(client.storage_is_golden());
        assert_eq!(client.staged_artifact(), Some(artifact));
    }

    #[test]
    fn release_test_maps_guest_output_into_its_error() {
        let directory = TempDir::new().unwrap();
        let artifact = directory.path().join("app.exe");
        fs::write(&artifact, "binary").unwrap();
        let client = TestVmClient::new(VmContainerState::Stopped)
            .with_guest_ready()
            .with_release_test_result(GuestTestResult::new(7, "out".to_owned(), "boom".to_owned()));

        let error =
            test_release::execute(TestRelease::try_new(artifact).unwrap(), &client).unwrap_err();

        assert!(matches!(
            error,
            TestReleaseError::GuestFailed { exit_code: 7, .. }
        ));
        assert!(error.to_string().contains("stdout:\nout"));
        assert!(error.to_string().contains("stderr:\nboom"));
    }

    #[test]
    fn release_test_times_out_while_the_guest_is_not_ready() {
        let directory = TempDir::new().unwrap();
        let artifact = directory.path().join("app.exe");
        fs::write(&artifact, "binary").unwrap();
        let client = TestVmClient::new(VmContainerState::Stopped)
            .with_release_test_result(GuestTestResult::new(0, String::new(), String::new()));

        let error =
            test_release::execute(TestRelease::try_new(artifact).unwrap(), &client).unwrap_err();

        assert!(matches!(error, TestReleaseError::Timeout { .. }));
        assert_eq!(client.staged_artifact(), None);
    }
}
