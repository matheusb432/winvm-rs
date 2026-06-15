//! dockur/windows adapter (ADR-0001) — drives `docker run/start/stop/inspect`.
//!
//! [`VmConfig`] maps onto dockur env vars: `VERSION`=version, `RAM_SIZE`=ram, `CPU_CORES`=cpus,
//! `DISK_SIZE`=disk, container name=name. Provisioning seams (deferred): `/oem/install.bat` for
//! debloat / run-the-build, `/shared` (SMB) for artifact hand-off.
//!
//! Methods are stubs for the the project task milestone: the seam is designed; provider automation lands
//! in a later handoff.

use std::path::Path;

use super::{Provider, ProviderError, VmConfig, VmStatus};

/// The dockur/windows backend.
pub struct Dockur {
    // ! held for the docker-lifecycle wiring the next handoff implements
    #[allow(dead_code)]
    config: VmConfig,
}

impl Dockur {
    /// Builds the adapter for a resolved [`VmConfig`].
    #[must_use]
    pub fn new(config: VmConfig) -> Self {
        Self { config }
    }
}

impl Provider for Dockur {
    fn create(&self) -> Result<(), ProviderError> {
        Err(ProviderError::NotImplemented("create"))
    }

    fn up(&self) -> Result<(), ProviderError> {
        Err(ProviderError::NotImplemented("up"))
    }

    fn down(&self) -> Result<(), ProviderError> {
        Err(ProviderError::NotImplemented("down"))
    }

    fn status(&self) -> Result<VmStatus, ProviderError> {
        Err(ProviderError::NotImplemented("status"))
    }

    fn test(&self, _artifact: &Path) -> Result<(), ProviderError> {
        Err(ProviderError::NotImplemented("test"))
    }
}
