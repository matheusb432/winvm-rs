//! Backend-agnostic VM provider seam (ADR-0001). The command surface depends only on the
//! [`Provider`] trait, so the VM backend (dockur today) can change without touching commands.

use std::{env, fmt, fs, path::Path, path::PathBuf};

use nutype::nutype;
use serde::Deserialize;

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

    fn send(&self, request: SendRequest) -> Result<SendReport, ProviderError>;

    /// The URL a human opens to use the running VM (dockur's web viewer), or `None` for a backend
    /// with no such viewer.
    fn viewer_url(&self) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendRequest {
    pub force: bool,
    pub paths: Vec<PathBuf>,
}

impl SendRequest {
    pub const DEFAULT_SOURCE_DIR: &'static str = "shared-vm";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReport {
    pub entries: Vec<SentEntry>,
    pub guest_root: GuestRoot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEntry {
    pub source: PathBuf,
    pub host_dest: PathBuf,
    pub name: TransferName,
    pub guest_dest: GuestPath,
}

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct TransferName(String);

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct GuestPath(String);

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct GuestRoot(String);

impl SentEntry {
    pub fn for_shared_root(
        source: PathBuf,
        host_dest: PathBuf,
        name: TransferName,
    ) -> Result<Self, ProviderError> {
        let guest_dest = GuestPath::try_new(format!("Desktop\\Shared\\{name}")).map_err(|err| {
            ProviderError::TransferNameInvalid {
                path: PathBuf::from(name.to_string()),
                reason: err.to_string(),
            }
        })?;
        Ok(Self {
            source,
            host_dest,
            name,
            guest_dest,
        })
    }
}

impl TransferName {
    pub fn from_source_path(path: &Path) -> Result<Self, ProviderError> {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Err(ProviderError::TransferNameInvalid {
                path: path.to_path_buf(),
                reason: "source path must end in a UTF-8 file or directory name".to_owned(),
            });
        };
        Self::try_new(name.to_owned()).map_err(|err| ProviderError::TransferNameInvalid {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })
    }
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

    /// Configuration could not be read or parsed.
    #[error("configuration error: {0}")]
    Config(String),

    /// The artifact passed to `test` does not exist or is not a regular file.
    #[error("artifact not found: {0}")]
    ArtifactNotFound(PathBuf),

    /// A runtime wait exceeded its configured timeout.
    #[error("timed out: {0}")]
    Timeout(String),

    /// The guest-side test runner reported a failing exit code.
    #[error("guest test failed: {0}")]
    GuestFailed(String),

    #[error("send source not found: {0}")]
    SendSourceNotFound(PathBuf),

    #[error("send source is not a regular file or directory: {0}")]
    SendSourceUnsupported(PathBuf),

    #[error("default send folder not found: {0}")]
    SendDefaultSourceNotFound(PathBuf),

    #[error("default send folder is empty: {0}")]
    SendDefaultSourceEmpty(PathBuf),

    #[error("destination already exists: {0}")]
    SendDestinationExists(PathBuf),

    #[error("invalid transfer name for {}: {reason}", path.display())]
    TransferNameInvalid { path: PathBuf, reason: String },

    #[error("transfer failed: {0}")]
    Transfer(String),
}

/// Resolved configuration a provider provisions from. [`Default`] yields the lean dockur
/// defaults; [`VmConfig::resolve`] layers `WINVM_RS_*` env vars over `winvm-rs.toml` over those
/// defaults.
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
    /// Host directory mounted into the dockur container as `/storage`.
    pub storage_dir: PathBuf,
    /// Host directory mounted into the dockur container as `/shared`.
    pub shared_dir: PathBuf,
    /// Host directory mounted into the dockur container as `/oem`.
    pub oem_dir: PathBuf,
    /// Host-side golden copy of `/storage`, used to reset before test runs.
    pub golden_dir: PathBuf,
    /// KVM device path.
    pub kvm_path: PathBuf,
    /// Host web viewer port mapped to container port 8006.
    pub web_port: u16,
    /// Host RDP port mapped to container port 3389.
    pub rdp_port: u16,
    /// Seconds to wait for the guest readiness probe.
    pub readiness_timeout_secs: u64,
    /// Seconds to wait for the guest-side test result.
    pub test_timeout_secs: u64,
}

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            version: WinVersion::Ltsc,
            ram: "4G".to_owned(),
            cpus: 2,
            disk: "64G".to_owned(),
            name: "winvm-rs".to_owned(),
            storage_dir: PathBuf::from(".winvm-rs/storage"),
            shared_dir: PathBuf::from(".winvm-rs/shared"),
            oem_dir: PathBuf::from(".winvm-rs/oem"),
            golden_dir: PathBuf::from(".winvm-rs/golden"),
            kvm_path: PathBuf::from("/dev/kvm"),
            web_port: 8006,
            rdp_port: 3389,
            readiness_timeout_secs: 300,
            test_timeout_secs: 3600,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VmConfigFile {
    version: Option<String>,
    ram: Option<String>,
    cpus: Option<u32>,
    disk: Option<String>,
    name: Option<String>,
    storage_dir: Option<PathBuf>,
    shared_dir: Option<PathBuf>,
    oem_dir: Option<PathBuf>,
    golden_dir: Option<PathBuf>,
    kvm_path: Option<PathBuf>,
    web_port: Option<u16>,
    rdp_port: Option<u16>,
    readiness_timeout_secs: Option<u64>,
    test_timeout_secs: Option<u64>,
}

impl VmConfig {
    pub fn resolve() -> Result<Self, ProviderError> {
        let explicit_path = env::var_os("WINVM_RS_CONFIG").map(PathBuf::from);
        let config_path = explicit_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("winvm-rs.toml"));
        let config = match fs::read_to_string(&config_path) {
            Ok(config) => Some(config),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound && explicit_path.is_none() => {
                None
            }
            Err(err) => {
                return Err(ProviderError::Config(format!(
                    "failed to read {}: {err}",
                    config_path.display()
                )));
            }
        };

        Self::resolve_from_sources(config.as_deref(), env::vars())
    }

    fn resolve_from_sources(
        config: Option<&str>,
        env_vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ProviderError> {
        let mut cfg = Self::default();
        if let Some(config) = config {
            let file: VmConfigFile = toml::from_str(config)
                .map_err(|err| ProviderError::Config(format!("invalid winvm-rs.toml: {err}")))?;
            cfg.apply_file(file)?;
        }
        cfg.apply_env(env_vars)?;
        Ok(cfg)
    }

    fn apply_file(&mut self, file: VmConfigFile) -> Result<(), ProviderError> {
        if let Some(version) = file.version {
            self.version = WinVersion::parse(&version)?;
        }
        if let Some(ram) = file.ram {
            self.ram = ram;
        }
        if let Some(cpus) = file.cpus {
            self.cpus = cpus;
        }
        if let Some(disk) = file.disk {
            self.disk = disk;
        }
        if let Some(name) = file.name {
            self.name = name;
        }
        if let Some(storage_dir) = file.storage_dir {
            self.storage_dir = storage_dir;
        }
        if let Some(shared_dir) = file.shared_dir {
            self.shared_dir = shared_dir;
        }
        if let Some(oem_dir) = file.oem_dir {
            self.oem_dir = oem_dir;
        }
        if let Some(golden_dir) = file.golden_dir {
            self.golden_dir = golden_dir;
        }
        if let Some(kvm_path) = file.kvm_path {
            self.kvm_path = kvm_path;
        }
        if let Some(web_port) = file.web_port {
            self.web_port = web_port;
        }
        if let Some(rdp_port) = file.rdp_port {
            self.rdp_port = rdp_port;
        }
        if let Some(readiness_timeout_secs) = file.readiness_timeout_secs {
            self.readiness_timeout_secs = readiness_timeout_secs;
        }
        if let Some(test_timeout_secs) = file.test_timeout_secs {
            self.test_timeout_secs = test_timeout_secs;
        }
        Ok(())
    }

    fn apply_env(
        &mut self,
        env_vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<(), ProviderError> {
        for (key, value) in env_vars {
            match key.as_str() {
                "WINVM_RS_VERSION" => self.version = WinVersion::parse(&value)?,
                "WINVM_RS_RAM" => self.ram = value,
                "WINVM_RS_CPUS" => self.cpus = parse_env(&key, &value)?,
                "WINVM_RS_DISK" => self.disk = value,
                "WINVM_RS_NAME" => self.name = value,
                "WINVM_RS_STORAGE_DIR" => self.storage_dir = PathBuf::from(value),
                "WINVM_RS_SHARED_DIR" => self.shared_dir = PathBuf::from(value),
                "WINVM_RS_OEM_DIR" => self.oem_dir = PathBuf::from(value),
                "WINVM_RS_GOLDEN_DIR" => self.golden_dir = PathBuf::from(value),
                "WINVM_RS_KVM_PATH" => self.kvm_path = PathBuf::from(value),
                "WINVM_RS_WEB_PORT" => self.web_port = parse_env(&key, &value)?,
                "WINVM_RS_RDP_PORT" => self.rdp_port = parse_env(&key, &value)?,
                "WINVM_RS_READINESS_TIMEOUT_SECS" => {
                    self.readiness_timeout_secs = parse_env(&key, &value)?;
                }
                "WINVM_RS_TEST_TIMEOUT_SECS" => {
                    self.test_timeout_secs = parse_env(&key, &value)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn parse_env<T>(name: &str, value: &str) -> Result<T, ProviderError>
where
    T: std::str::FromStr,
{
    value
        .parse::<T>()
        .map_err(|_| ProviderError::Config(format!("{name} must be a valid number, got `{value}`")))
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
    fn parse(value: &str) -> Result<Self, ProviderError> {
        match value {
            "11l" | "ltsc" | "Ltsc" | "LTSC" => Ok(Self::Ltsc),
            "11" | "pro" | "Pro" | "PRO" => Ok(Self::Pro),
            "11e" | "enterprise" | "Enterprise" | "ENTERPRISE" => Ok(Self::Enterprise),
            "" => Err(ProviderError::Config("version cannot be empty".to_owned())),
            custom => Ok(Self::Custom(custom.to_owned())),
        }
    }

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

    #[test]
    fn config_resolves_file_then_env_overrides() {
        let cfg = VmConfig::resolve_from_sources(
            Some(
                r#"
                version = "11"
                ram = "8G"
                cpus = 4
                disk = "96G"
                name = "file-name"
                storage_dir = "state/storage"
                shared_dir = "state/shared"
                oem_dir = "state/oem"
                golden_dir = "state/golden"
                web_port = 18006
                rdp_port = 13389
                readiness_timeout_secs = 30
                test_timeout_secs = 90
                "#,
            ),
            [
                ("WINVM_RS_RAM".to_owned(), "12G".to_owned()),
                ("WINVM_RS_CPUS".to_owned(), "6".to_owned()),
                ("WINVM_RS_NAME".to_owned(), "env-name".to_owned()),
            ],
        )
        .unwrap();

        assert_eq!(cfg.version, WinVersion::Pro);
        assert_eq!(cfg.ram, "12G");
        assert_eq!(cfg.cpus, 6);
        assert_eq!(cfg.disk, "96G");
        assert_eq!(cfg.name, "env-name");
        assert_eq!(cfg.storage_dir, Path::new("state/storage"));
        assert_eq!(cfg.shared_dir, Path::new("state/shared"));
        assert_eq!(cfg.oem_dir, Path::new("state/oem"));
        assert_eq!(cfg.golden_dir, Path::new("state/golden"));
        assert_eq!(cfg.web_port, 18006);
        assert_eq!(cfg.rdp_port, 13389);
        assert_eq!(cfg.readiness_timeout_secs, 30);
        assert_eq!(cfg.test_timeout_secs, 90);
    }

    #[test]
    fn invalid_numeric_env_is_rejected() {
        let err =
            VmConfig::resolve_from_sources(None, [("WINVM_RS_CPUS".to_owned(), "many".to_owned())])
                .unwrap_err();

        assert!(err.to_string().contains("WINVM_RS_CPUS"));
    }
}
