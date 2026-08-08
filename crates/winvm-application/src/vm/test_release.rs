use std::path::{Path, PathBuf};

use thiserror::Error;

use super::ExternalError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseArtifactPath {
    path: PathBuf,
    file_name: String,
}

impl ReleaseArtifactPath {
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
pub struct TestRelease {
    artifact: ReleaseArtifactPath,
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
            artifact: ReleaseArtifactPath { path, file_name },
        })
    }

    #[must_use]
    pub fn into_artifact(self) -> ReleaseArtifactPath {
        self.artifact
    }
}

pub trait ReleaseTestEnvironment {
    fn validate_release_artifact(
        &self,
        artifact: &ReleaseArtifactPath,
    ) -> Result<(), TestReleaseError>;

    fn validate_release_test_host(&self) -> Result<(), TestReleaseError>;

    fn ensure_release_test_vm_exists(&self) -> Result<(), TestReleaseError>;

    fn stop_release_test_vm(&self) -> Result<(), TestReleaseError>;

    fn reset_release_test_storage(&self) -> Result<(), TestReleaseError>;

    fn start_release_test_vm(&self) -> Result<(), TestReleaseError>;

    fn wait_for_release_test_vm(&self) -> Result<(), TestReleaseError>;

    fn stage_release_artifact(
        &self,
        artifact: &ReleaseArtifactPath,
    ) -> Result<(), TestReleaseError>;

    fn wait_for_release_test_result(&self) -> Result<(), TestReleaseError>;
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
    External(#[from] ExternalError),
}

pub fn execute(
    request: TestRelease,
    environment: &impl ReleaseTestEnvironment,
) -> Result<(), TestReleaseError> {
    let artifact = request.into_artifact();
    environment.validate_release_artifact(&artifact)?;
    environment.validate_release_test_host()?;
    environment.ensure_release_test_vm_exists()?;
    environment.stop_release_test_vm()?;
    environment.reset_release_test_storage()?;
    environment.start_release_test_vm()?;
    environment.wait_for_release_test_vm()?;
    environment.stage_release_artifact(&artifact)?;
    environment.wait_for_release_test_result()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestState {
        Initial,
        ArtifactValidated,
        HostValidated,
        VmFound,
        VmStopped,
        StorageReset,
        VmStarted,
        VmReady,
        ArtifactStaged,
        Completed,
    }

    struct InMemoryReleaseTest {
        state: Cell<TestState>,
    }

    impl InMemoryReleaseTest {
        fn new() -> Self {
            Self {
                state: Cell::new(TestState::Initial),
            }
        }

        fn transition(&self, expected: TestState, next: TestState) -> Result<(), TestReleaseError> {
            if self.state.get() != expected {
                return Err(ExternalError::Command {
                    message: format!(
                        "invalid release-test transition from {:?}; expected {expected:?}",
                        self.state.get()
                    ),
                }
                .into());
            }
            self.state.set(next);
            Ok(())
        }
    }

    impl ReleaseTestEnvironment for InMemoryReleaseTest {
        fn validate_release_artifact(
            &self,
            _artifact: &ReleaseArtifactPath,
        ) -> Result<(), TestReleaseError> {
            self.transition(TestState::Initial, TestState::ArtifactValidated)
        }

        fn validate_release_test_host(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::ArtifactValidated, TestState::HostValidated)
        }

        fn ensure_release_test_vm_exists(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::HostValidated, TestState::VmFound)
        }

        fn stop_release_test_vm(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::VmFound, TestState::VmStopped)
        }

        fn reset_release_test_storage(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::VmStopped, TestState::StorageReset)
        }

        fn start_release_test_vm(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::StorageReset, TestState::VmStarted)
        }

        fn wait_for_release_test_vm(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::VmStarted, TestState::VmReady)
        }

        fn stage_release_artifact(
            &self,
            _artifact: &ReleaseArtifactPath,
        ) -> Result<(), TestReleaseError> {
            self.transition(TestState::VmReady, TestState::ArtifactStaged)
        }

        fn wait_for_release_test_result(&self) -> Result<(), TestReleaseError> {
            self.transition(TestState::ArtifactStaged, TestState::Completed)
        }
    }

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
        let environment = InMemoryReleaseTest::new();
        let request = TestRelease::try_new(PathBuf::from("dist/app.exe")).unwrap();

        execute(request, &environment).unwrap();

        assert_eq!(environment.state.get(), TestState::Completed);
    }
}
