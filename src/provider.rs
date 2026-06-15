//! Backend-agnostic VM provider seam (ADR-0001). The command surface depends only on the
//! [`Provider`] trait, so the VM backend (dockur today) can change without touching commands.

use std::fmt;
use std::path::Path;

pub mod dockur;

/// A VM backend winvm-rs drives. One implementation per provider; lifecycle methods map 1:1 to
/// the CLI commands. The provider owns its [`VmConfig`] (constructed once), so methods stay
/// param-light.
pub trait Provider {
    /// Provisions a new VM — the first-time install (slow: downloads the ISO and runs the
    /// unattended Windows setup).
    ///
    /// # Errors
    ///
    /// [`ProviderError::AlreadyExists`] if a VM is already provisioned, or a backend failure.
    fn create(&self) -> Result<(), ProviderError>;

    /// Starts an existing, stopped VM.
    ///
    /// # Errors
    ///
    /// [`ProviderError::NotCreated`] if no VM exists, or a backend failure.
    fn up(&self) -> Result<(), ProviderError>;

    /// Stops a running VM.
    ///
    /// # Errors
    ///
    /// [`ProviderError::NotCreated`] if no VM exists, or a backend failure.
    fn down(&self) -> Result<(), ProviderError>;

    /// Reports the VM's current lifecycle state.
    ///
    /// # Errors
    ///
    /// A backend failure while querying state (an absent VM is [`VmStatus::NotCreated`], not an
    /// error).
    fn status(&self) -> Result<VmStatus, ProviderError>;

    /// Copies a build artifact into the VM and runs it.
    ///
    /// # Errors
    ///
    /// [`ProviderError::NotCreated`] if no VM exists, or a backend failure.
    fn test(&self, artifact: &Path) -> Result<(), ProviderError>;
}

/// Backend-agnostic VM lifecycle state. A provider maps its native state (for dockur, `docker
/// inspect` plus a readiness probe) onto these variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmStatus {
    /// No VM exists yet (never created, or destroyed).
    NotCreated,
    /// The VM exists and is installing Windows (first boot, unattended setup running).
    Provisioning,
    /// The VM exists but is stopped.
    Stopped,
    /// The VM is running and reachable.
    Running,
    /// The state could not be determined.
    Unknown,
}

impl fmt::Display for VmStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::NotCreated => "not created",
            Self::Provisioning => "provisioning",
            Self::Stopped => "stopped",
            Self::Running => "running",
            Self::Unknown => "unknown",
        };
        f.write_str(label)
    }
}

/// What a backend operation can fail with. Typed so the command layer can produce clear messages
/// and stable exit codes; `?` lifts these into `anyhow` at the application boundary.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The backend tool (e.g. `docker`) is not installed or not on `PATH`.
    #[error("backend tool not found on PATH: {0}")]
    BackendUnavailable(String),

    /// KVM acceleration is required but unavailable.
    #[error("KVM acceleration unavailable: {0}")]
    KvmUnavailable(String),

    /// The operation needs a VM that does not exist yet.
    #[error("no VM exists yet; run `winvm-rs create` first")]
    NotCreated,

    /// `create` was asked to provision a VM that already exists.
    #[error("a VM already exists")]
    AlreadyExists,

    /// The backend command ran but failed.
    #[error("backend command failed: {0}")]
    Backend(String),

    /// The operation is not yet implemented. Scaffold milestone (the project task): the seam is designed;
    /// provider automation lands in a later handoff.
    #[error("not yet implemented: {0}")]
    NotImplemented(&'static str),
}

/// Resolved configuration a provider provisions from. [`Default`] yields the lean dockur
/// defaults; a future `resolve()` will layer `WINVM_RS_*` env vars → a config file → these
/// defaults (clap's `env` feature is already enabled for that wiring).
#[derive(Debug, Clone)]
pub struct VmConfig {
    /// Windows edition (lean by default).
    pub version: WinVersion,
    /// dockur `RAM_SIZE`, e.g. `"4G"`.
    pub ram: String,
    /// dockur `CPU_CORES`.
    pub cpus: u32,
    /// dockur `DISK_SIZE`, e.g. `"64G"`.
    pub disk: String,
    /// Container / VM identity.
    pub name: String,
}

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            version: WinVersion::Ltsc,
            ram: "4G".to_owned(),
            cpus: 2,
            disk: "64G".to_owned(),
            name: "winvm-rs".to_owned(),
        }
    }
}

/// Windows 11 edition, mapped to dockur's `VERSION`. Modeled as an enum (not a raw string) so the
/// lean default is explicit and unsupported editions are unrepresentable; [`WinVersion::Custom`]
/// carries a tiny/IoT-LTSC ISO URL or local path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinVersion {
    /// Win11 LTSC (`11l`) — the lean default.
    Ltsc,
    /// Win11 Pro (`11`).
    Pro,
    /// Win11 Enterprise (`11e`).
    Enterprise,
    /// A custom ISO (URL or local path) passed straight to dockur.
    Custom(String),
}

impl WinVersion {
    /// Returns the `VERSION` value dockur/windows expects.
    #[must_use]
    pub fn as_dockur(&self) -> &str {
        match self {
            Self::Ltsc => "11l",
            Self::Pro => "11",
            Self::Enterprise => "11e",
            Self::Custom(spec) => spec,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lean_default_is_win11_ltsc() {
        let cfg = VmConfig::default();
        assert_eq!(cfg.version, WinVersion::Ltsc);
        assert_eq!(cfg.version.as_dockur(), "11l");
    }

    #[test]
    fn editions_map_to_dockur_version_strings() {
        assert_eq!(WinVersion::Pro.as_dockur(), "11");
        assert_eq!(WinVersion::Enterprise.as_dockur(), "11e");
        assert_eq!(
            WinVersion::Custom("https://x/tiny.iso".into()).as_dockur(),
            "https://x/tiny.iso"
        );
    }

    #[test]
    fn status_displays_human_labels() {
        assert_eq!(VmStatus::NotCreated.to_string(), "not created");
        assert_eq!(VmStatus::Running.to_string(), "running");
    }
}
