use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use super::vm_client::{
    GuestTestResult, ReleaseArtifact, ViewerUrl, VmAcceleration, VmClient, VmClientError,
    VmContainerState, VmStorageObservation,
};

pub(super) struct TestVmClient {
    state: Mutex<TestVmState>,
    configured_shared_directory: PathBuf,
    discovered_shared_directory: Option<PathBuf>,
    shared_discovery_fails: bool,
}

struct TestVmState {
    acceleration: VmAcceleration,
    container_state: VmContainerState,
    guest_is_ready: bool,
    storage_observation: VmStorageObservation,
    storage_is_golden: bool,
    staged_artifact: Option<PathBuf>,
    release_test_result: Option<GuestTestResult>,
}

impl TestVmClient {
    pub(super) fn new(container_state: VmContainerState) -> Self {
        Self {
            state: Mutex::new(TestVmState {
                acceleration: VmAcceleration::Available,
                container_state,
                guest_is_ready: false,
                storage_observation: VmStorageObservation::new(
                    PathBuf::from("storage"),
                    true,
                    true,
                ),
                storage_is_golden: false,
                staged_artifact: None,
                release_test_result: None,
            }),
            configured_shared_directory: PathBuf::from("shared"),
            discovered_shared_directory: None,
            shared_discovery_fails: false,
        }
    }

    pub(super) fn with_acceleration_unavailable(self, path: PathBuf) -> Self {
        self.state().acceleration = VmAcceleration::Unavailable { path };
        self
    }

    pub(super) fn with_guest_ready(self) -> Self {
        self.state().guest_is_ready = true;
        self
    }

    pub(super) fn with_storage(
        self,
        storage_observation: VmStorageObservation,
        storage_is_golden: bool,
    ) -> Self {
        let mut state = self.state();
        state.storage_observation = storage_observation;
        state.storage_is_golden = storage_is_golden;
        drop(state);
        self
    }

    pub(super) fn with_release_test_result(self, result: GuestTestResult) -> Self {
        self.state().release_test_result = Some(result);
        self
    }

    pub(super) fn with_shared_directories(
        mut self,
        configured: PathBuf,
        discovered: Option<PathBuf>,
    ) -> Self {
        self.configured_shared_directory = configured;
        self.discovered_shared_directory = discovered;
        self
    }

    pub(super) fn with_shared_discovery_failure(mut self) -> Self {
        self.shared_discovery_fails = true;
        self
    }

    pub(super) fn container_state(&self) -> VmContainerState {
        self.state().container_state
    }

    pub(super) fn storage_is_golden(&self) -> bool {
        self.state().storage_is_golden
    }

    pub(super) fn staged_artifact(&self) -> Option<PathBuf> {
        self.state().staged_artifact.clone()
    }

    fn state(&self) -> MutexGuard<'_, TestVmState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl VmClient for TestVmClient {
    fn acceleration(&self) -> VmAcceleration {
        self.state().acceleration.clone()
    }

    fn inspect(&self) -> Result<VmContainerState, VmClientError> {
        Ok(self.state().container_state)
    }

    fn guest_is_ready(&self) -> bool {
        self.state().guest_is_ready
    }

    fn provision(&self) -> Result<(), VmClientError> {
        let mut state = self.state();
        if state.container_state != VmContainerState::NotCreated {
            return Err(VmClientError::Command {
                message: "cannot provision an existing VM".to_owned(),
            });
        }
        state.container_state = VmContainerState::Running;
        Ok(())
    }

    fn start(&self) -> Result<(), VmClientError> {
        let mut state = self.state();
        if !matches!(
            state.container_state,
            VmContainerState::Stopped | VmContainerState::Unknown
        ) {
            return Err(VmClientError::Command {
                message: "cannot start a VM that is not stopped".to_owned(),
            });
        }
        state.container_state = VmContainerState::Running;
        Ok(())
    }

    fn stop(&self) -> Result<(), VmClientError> {
        let mut state = self.state();
        if state.container_state != VmContainerState::Running {
            return Err(VmClientError::Command {
                message: "cannot stop a VM that is not running".to_owned(),
            });
        }
        state.container_state = VmContainerState::Stopped;
        Ok(())
    }

    fn configured_shared_directory(&self) -> &Path {
        &self.configured_shared_directory
    }

    fn discover_shared_directory(&self) -> Result<Option<PathBuf>, VmClientError> {
        if self.shared_discovery_fails {
            return Err(VmClientError::Command {
                message: "shared-directory discovery failed".to_owned(),
            });
        }
        Ok(self.discovered_shared_directory.clone())
    }

    fn storage_observation(&self) -> VmStorageObservation {
        self.state().storage_observation.clone()
    }

    fn seed_golden_storage(&self) -> Result<(), VmClientError> {
        let mut state = self.state();
        if state.container_state == VmContainerState::Running {
            return Err(VmClientError::Command {
                message: "cannot seed golden storage while the VM is running".to_owned(),
            });
        }
        let storage_directory = state.storage_observation.storage_directory().to_path_buf();
        state.storage_observation = VmStorageObservation::new(storage_directory, true, true);
        Ok(())
    }

    fn restore_golden_storage(&self) -> Result<(), VmClientError> {
        let mut state = self.state();
        if state.container_state == VmContainerState::Running {
            return Err(VmClientError::Command {
                message: "cannot restore golden storage while the VM is running".to_owned(),
            });
        }
        let storage_directory = state.storage_observation.storage_directory().to_path_buf();
        state.storage_observation = VmStorageObservation::new(storage_directory, true, true);
        state.storage_is_golden = true;
        Ok(())
    }

    fn stage_release_artifact(&self, artifact: &ReleaseArtifact) -> Result<(), VmClientError> {
        let mut state = self.state();
        if state.container_state != VmContainerState::Running || !state.guest_is_ready {
            return Err(VmClientError::Command {
                message: "cannot stage an artifact before the guest is ready".to_owned(),
            });
        }
        state.staged_artifact = Some(artifact.as_path().to_path_buf());
        Ok(())
    }

    fn read_release_test_result(&self) -> Result<Option<GuestTestResult>, VmClientError> {
        Ok(self.state().release_test_result.clone())
    }

    fn readiness_timeout(&self) -> Duration {
        Duration::from_millis(10)
    }

    fn release_test_timeout(&self) -> Duration {
        Duration::from_millis(10)
    }

    fn viewer_url(&self) -> ViewerUrl {
        ViewerUrl::localhost(8006)
    }
}
