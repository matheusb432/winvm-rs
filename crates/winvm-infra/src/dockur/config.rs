use std::{
    env, fs,
    num::{NonZeroU16, NonZeroU32, NonZeroU64},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use thiserror::Error;

const ENVIRONMENT_KEYS: [&str; 14] = [
    "WINVM_RS_VERSION",
    "WINVM_RS_RAM",
    "WINVM_RS_CPUS",
    "WINVM_RS_DISK",
    "WINVM_RS_NAME",
    "WINVM_RS_STORAGE_DIR",
    "WINVM_RS_SHARED_DIR",
    "WINVM_RS_OEM_DIR",
    "WINVM_RS_GOLDEN_DIR",
    "WINVM_RS_KVM_PATH",
    "WINVM_RS_WEB_PORT",
    "WINVM_RS_RDP_PORT",
    "WINVM_RS_READINESS_TIMEOUT_SECS",
    "WINVM_RS_TEST_TIMEOUT_SECS",
];

#[derive(Debug, Clone)]
pub struct DockurConfig {
    version: WindowsVersion,
    ram_size: ResourceSize,
    cpu_count: NonZeroU32,
    disk_size: ResourceSize,
    container_name: ContainerName,
    directories: DockurDirectories,
    kvm_path: PathBuf,
    ports: DockurPorts,
    timeouts: DockurTimeouts,
}

#[derive(Debug, Clone)]
struct DockurDirectories {
    storage: PathBuf,
    shared: PathBuf,
    oem: PathBuf,
    golden: PathBuf,
}

#[derive(Debug, Clone, Copy)]
struct DockurPorts {
    web: NonZeroU16,
    rdp: NonZeroU16,
}

#[derive(Debug, Clone, Copy)]
struct DockurTimeouts {
    readiness: Duration,
    release_test: Duration,
}

#[derive(Debug, Clone)]
struct ResourceSize(String);

#[derive(Debug, Clone)]
struct ContainerName(String);

#[derive(Debug, Clone, PartialEq, Eq)]
enum WindowsVersion {
    Ltsc,
    Pro,
    Enterprise,
    Custom(String),
}

#[derive(Debug)]
struct ConfigurationRoot(PathBuf);

impl ConfigurationRoot {
    fn try_new(path: PathBuf) -> Result<Self, ResolveDockurConfigError> {
        if !path.is_absolute() {
            return Err(ResolveDockurConfigError::InvalidValue {
                name: "configuration_root",
                value: path.display().to_string(),
                reason: "configuration root must use an absolute path",
            });
        }
        Ok(Self(path))
    }

    fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }

    fn resolve(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.join(path)
        }
    }
}

impl DockurConfig {
    fn defaults_in(root: &ConfigurationRoot) -> Self {
        Self {
            version: WindowsVersion::Ltsc,
            ram_size: ResourceSize("4G".to_owned()),
            cpu_count: NonZeroU32::new(2).unwrap_or(NonZeroU32::MIN),
            disk_size: ResourceSize("64G".to_owned()),
            container_name: ContainerName("winvm-rs".to_owned()),
            directories: DockurDirectories {
                storage: root.join(".winvm-rs/storage"),
                shared: root.join(".winvm-rs/shared"),
                oem: root.join(".winvm-rs/oem"),
                golden: root.join(".winvm-rs/golden"),
            },
            kvm_path: PathBuf::from("/dev/kvm"),
            ports: DockurPorts {
                web: NonZeroU16::new(8006).unwrap_or(NonZeroU16::MIN),
                rdp: NonZeroU16::new(3389).unwrap_or(NonZeroU16::MIN),
            },
            timeouts: DockurTimeouts {
                readiness: Duration::from_mins(5),
                release_test: Duration::from_hours(1),
            },
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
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

#[derive(Debug, Error)]
pub enum ResolveDockurConfigError {
    #[error("configuration error: failed to read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("configuration error: invalid {}: {source}", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("configuration error: {name} cannot be empty")]
    Empty { name: &'static str },

    #[error("configuration error: {name} must be a non-zero number, got `{value}`")]
    Number { name: &'static str, value: String },

    #[error("configuration error: {name} contains non-UTF-8 data")]
    NonUtf8 { name: &'static str },

    #[error("configuration error: invalid {name} `{value}`: {reason}")]
    InvalidValue {
        name: &'static str,
        value: String,
        reason: &'static str,
    },

    #[error(
        "configuration error: {first_name} {} overlaps {second_name} {}",
        first.display(),
        second.display()
    )]
    OverlappingDirectories {
        first_name: &'static str,
        first: PathBuf,
        second_name: &'static str,
        second: PathBuf,
    },
}

impl DockurConfig {
    pub fn resolve_in(configuration_root: PathBuf) -> Result<Self, ResolveDockurConfigError> {
        let configuration_root = ConfigurationRoot::try_new(configuration_root)?;
        let explicit_path = env::var_os("WINVM_RS_CONFIG").map(PathBuf::from);
        let config_path = explicit_path.as_deref().map_or_else(
            || configuration_root.join("winvm-rs.toml"),
            |path| configuration_root.resolve(path),
        );
        let config_source = match fs::read_to_string(&config_path) {
            Ok(source) => Some(source),
            Err(source)
                if source.kind() == std::io::ErrorKind::NotFound && explicit_path.is_none() =>
            {
                None
            }
            Err(source) => {
                return Err(ResolveDockurConfigError::Read {
                    path: config_path,
                    source,
                });
            }
        };

        Self::resolve_from_sources(
            &configuration_root,
            config_source
                .as_deref()
                .map(|source| (config_path.as_path(), source)),
            environment_values()?,
        )
    }

    fn resolve_from_sources(
        configuration_root: &ConfigurationRoot,
        config_source: Option<(&Path, &str)>,
        environment: impl IntoIterator<Item = (&'static str, String)>,
    ) -> Result<Self, ResolveDockurConfigError> {
        let mut config = Self::defaults_in(configuration_root);
        if let Some((path, source)) = config_source {
            let file =
                toml::from_str(source).map_err(|source| ResolveDockurConfigError::Parse {
                    path: path.to_path_buf(),
                    source,
                })?;
            config.apply_file(file)?;
        }
        config.apply_environment(environment)?;
        config.validate(configuration_root)?;
        Ok(config)
    }

    fn apply_file(&mut self, file: ConfigFile) -> Result<(), ResolveDockurConfigError> {
        if let Some(value) = file.version {
            self.version = WindowsVersion::parse("version", value)?;
        }
        if let Some(value) = file.ram {
            self.ram_size = ResourceSize::parse("ram", value)?;
        }
        if let Some(value) = file.cpus {
            self.cpu_count = parse_non_zero("cpus", value.to_string())?;
        }
        if let Some(value) = file.disk {
            self.disk_size = ResourceSize::parse("disk", value)?;
        }
        if let Some(value) = file.name {
            self.container_name = ContainerName::parse("name", value)?;
        }
        if let Some(value) = file.storage_dir {
            self.directories.storage = value;
        }
        if let Some(value) = file.shared_dir {
            self.directories.shared = value;
        }
        if let Some(value) = file.oem_dir {
            self.directories.oem = value;
        }
        if let Some(value) = file.golden_dir {
            self.directories.golden = value;
        }
        if let Some(value) = file.kvm_path {
            self.kvm_path = value;
        }
        if let Some(value) = file.web_port {
            self.ports.web = parse_non_zero("web_port", value.to_string())?;
        }
        if let Some(value) = file.rdp_port {
            self.ports.rdp = parse_non_zero("rdp_port", value.to_string())?;
        }
        if let Some(value) = file.readiness_timeout_secs {
            self.timeouts.readiness = Duration::from_secs(
                parse_non_zero::<NonZeroU64>("readiness_timeout_secs", value.to_string())?.get(),
            );
        }
        if let Some(value) = file.test_timeout_secs {
            self.timeouts.release_test = Duration::from_secs(
                parse_non_zero::<NonZeroU64>("test_timeout_secs", value.to_string())?.get(),
            );
        }
        Ok(())
    }

    fn apply_environment(
        &mut self,
        environment: impl IntoIterator<Item = (&'static str, String)>,
    ) -> Result<(), ResolveDockurConfigError> {
        for (name, value) in environment {
            match name {
                "WINVM_RS_VERSION" => self.version = WindowsVersion::parse(name, value)?,
                "WINVM_RS_RAM" => self.ram_size = ResourceSize::parse(name, value)?,
                "WINVM_RS_CPUS" => self.cpu_count = parse_non_zero(name, value)?,
                "WINVM_RS_DISK" => self.disk_size = ResourceSize::parse(name, value)?,
                "WINVM_RS_NAME" => self.container_name = ContainerName::parse(name, value)?,
                "WINVM_RS_STORAGE_DIR" => self.directories.storage = PathBuf::from(value),
                "WINVM_RS_SHARED_DIR" => self.directories.shared = PathBuf::from(value),
                "WINVM_RS_OEM_DIR" => self.directories.oem = PathBuf::from(value),
                "WINVM_RS_GOLDEN_DIR" => self.directories.golden = PathBuf::from(value),
                "WINVM_RS_KVM_PATH" => self.kvm_path = PathBuf::from(value),
                "WINVM_RS_WEB_PORT" => self.ports.web = parse_non_zero(name, value)?,
                "WINVM_RS_RDP_PORT" => self.ports.rdp = parse_non_zero(name, value)?,
                "WINVM_RS_READINESS_TIMEOUT_SECS" => {
                    self.timeouts.readiness =
                        Duration::from_secs(parse_non_zero::<NonZeroU64>(name, value)?.get());
                }
                "WINVM_RS_TEST_TIMEOUT_SECS" => {
                    self.timeouts.release_test =
                        Duration::from_secs(parse_non_zero::<NonZeroU64>(name, value)?.get());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate(
        &mut self,
        configuration_root: &ConfigurationRoot,
    ) -> Result<(), ResolveDockurConfigError> {
        self.directories.storage =
            resolve_path(configuration_root, "storage_dir", &self.directories.storage)?;
        self.directories.shared =
            resolve_path(configuration_root, "shared_dir", &self.directories.shared)?;
        self.directories.oem = resolve_path(configuration_root, "oem_dir", &self.directories.oem)?;
        self.directories.golden =
            resolve_path(configuration_root, "golden_dir", &self.directories.golden)?;
        self.kvm_path = resolve_path(configuration_root, "kvm_path", &self.kvm_path)?;

        let directories = [
            ("storage_dir", self.storage_directory()),
            ("shared_dir", self.shared_directory()),
            ("oem_dir", self.oem_directory()),
            ("golden_dir", self.golden_directory()),
        ];
        for (index, &(first_name, first)) in directories.iter().enumerate() {
            if let Some(&(second_name, second)) = directories[index + 1..]
                .iter()
                .find(|(_, second)| first.starts_with(second) || second.starts_with(first))
            {
                return Err(ResolveDockurConfigError::OverlappingDirectories {
                    first_name,
                    first: first.to_path_buf(),
                    second_name,
                    second: second.to_path_buf(),
                });
            }
        }
        Ok(())
    }

    pub(super) fn version(&self) -> &str {
        self.version.as_dockur()
    }

    pub(super) fn ram_size(&self) -> &str {
        &self.ram_size.0
    }

    pub(super) fn cpu_count(&self) -> NonZeroU32 {
        self.cpu_count
    }

    pub(super) fn disk_size(&self) -> &str {
        &self.disk_size.0
    }

    pub(super) fn container_name(&self) -> &str {
        &self.container_name.0
    }

    pub(super) fn storage_directory(&self) -> &Path {
        &self.directories.storage
    }

    pub(super) fn shared_directory(&self) -> &Path {
        &self.directories.shared
    }

    pub(super) fn oem_directory(&self) -> &Path {
        &self.directories.oem
    }

    pub(super) fn golden_directory(&self) -> &Path {
        &self.directories.golden
    }

    pub(super) fn kvm_path(&self) -> &Path {
        &self.kvm_path
    }

    pub(super) fn web_port(&self) -> NonZeroU16 {
        self.ports.web
    }

    pub(super) fn rdp_port(&self) -> NonZeroU16 {
        self.ports.rdp
    }

    pub(super) fn readiness_timeout(&self) -> Duration {
        self.timeouts.readiness
    }

    pub(super) fn release_test_timeout(&self) -> Duration {
        self.timeouts.release_test
    }

    #[cfg(test)]
    pub(super) fn for_test(root: &Path, rdp_port: NonZeroU16) -> Self {
        Self {
            version: WindowsVersion::Ltsc,
            ram_size: ResourceSize("8G".to_owned()),
            cpu_count: NonZeroU32::new(4).unwrap_or(NonZeroU32::MIN),
            disk_size: ResourceSize("96G".to_owned()),
            container_name: ContainerName("wvm-test".to_owned()),
            directories: DockurDirectories {
                storage: root.join("storage"),
                shared: root.join("shared"),
                oem: root.join("oem"),
                golden: root.join("golden"),
            },
            kvm_path: root.join("kvm"),
            ports: DockurPorts {
                web: NonZeroU16::new(18006).unwrap_or(NonZeroU16::MIN),
                rdp: rdp_port,
            },
            timeouts: DockurTimeouts {
                readiness: Duration::from_secs(1),
                release_test: Duration::from_secs(1),
            },
        }
    }
}

impl ResourceSize {
    fn parse(name: &'static str, value: String) -> Result<Self, ResolveDockurConfigError> {
        if value.trim().is_empty() {
            Err(ResolveDockurConfigError::Empty { name })
        } else {
            Ok(Self(value))
        }
    }
}

impl ContainerName {
    fn parse(name: &'static str, value: String) -> Result<Self, ResolveDockurConfigError> {
        if value.trim().is_empty() {
            return Err(ResolveDockurConfigError::Empty { name });
        }
        let mut bytes = value.bytes();
        let valid = bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
        if !valid {
            return Err(ResolveDockurConfigError::InvalidValue {
                name,
                value,
                reason: "container names must start with an ASCII letter or digit and contain only letters, digits, period, underscore, or hyphen",
            });
        }
        Ok(Self(value))
    }
}

impl WindowsVersion {
    fn parse(name: &'static str, value: String) -> Result<Self, ResolveDockurConfigError> {
        match value.as_str() {
            "11l" | "ltsc" | "Ltsc" | "LTSC" => Ok(Self::Ltsc),
            "11" | "pro" | "Pro" | "PRO" => Ok(Self::Pro),
            "11e" | "enterprise" | "Enterprise" | "ENTERPRISE" => Ok(Self::Enterprise),
            "" => Err(ResolveDockurConfigError::Empty { name }),
            _ => Ok(Self::Custom(value)),
        }
    }

    fn as_dockur(&self) -> &str {
        match self {
            Self::Ltsc => "11l",
            Self::Pro => "11",
            Self::Enterprise => "11e",
            Self::Custom(value) => value,
        }
    }
}

fn parse_non_zero<T>(name: &'static str, value: String) -> Result<T, ResolveDockurConfigError>
where
    T: std::str::FromStr,
{
    value
        .parse()
        .map_err(|_| ResolveDockurConfigError::Number { name, value })
}

fn environment_values() -> Result<Vec<(&'static str, String)>, ResolveDockurConfigError> {
    ENVIRONMENT_KEYS
        .into_iter()
        .filter_map(|name| env::var_os(name).map(|value| (name, value)))
        .map(|(name, value)| {
            value
                .into_string()
                .map(|value| (name, value))
                .map_err(|_| ResolveDockurConfigError::NonUtf8 { name })
        })
        .collect()
}

fn resolve_path(
    configuration_root: &ConfigurationRoot,
    name: &'static str,
    path: &Path,
) -> Result<PathBuf, ResolveDockurConfigError> {
    let mut has_normal_component = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => has_normal_component = true,
            Component::ParentDir => {
                return Err(ResolveDockurConfigError::InvalidValue {
                    name,
                    value: path.display().to_string(),
                    reason: "paths cannot contain parent-directory components",
                });
            }
            Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
        }
    }
    if !has_normal_component {
        return Err(ResolveDockurConfigError::InvalidValue {
            name,
            value: path.display().to_string(),
            reason: "path must identify a file or directory below a filesystem root",
        });
    }
    Ok(configuration_root.resolve(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configuration_root() -> ConfigurationRoot {
        ConfigurationRoot::try_new(PathBuf::from(env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn configuration_root_must_be_absolute() {
        let error = ConfigurationRoot::try_new(PathBuf::from("relative-root")).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("configuration root must use an absolute path")
        );
    }

    #[test]
    fn default_paths_are_rooted_in_the_configuration_directory() {
        let root = configuration_root();

        let config = DockurConfig::resolve_from_sources(
            &root,
            None,
            std::iter::empty::<(&'static str, String)>(),
        )
        .unwrap();

        assert_eq!(config.storage_directory(), root.join(".winvm-rs/storage"));
        assert_eq!(config.shared_directory(), root.join(".winvm-rs/shared"));
        assert_eq!(config.oem_directory(), root.join(".winvm-rs/oem"));
        assert_eq!(config.golden_directory(), root.join(".winvm-rs/golden"));
    }

    #[test]
    fn configuration_layers_environment_over_file_over_defaults() {
        let root = configuration_root();
        let config = DockurConfig::resolve_from_sources(
            &root,
            Some((
                Path::new("custom.toml"),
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
            )),
            [
                ("WINVM_RS_RAM", "12G".to_owned()),
                ("WINVM_RS_CPUS", "6".to_owned()),
                ("WINVM_RS_NAME", "env-name".to_owned()),
            ],
        )
        .unwrap();

        assert_eq!(config.version(), "11");
        assert_eq!(config.ram_size(), "12G");
        assert_eq!(config.cpu_count().get(), 6);
        assert_eq!(config.disk_size(), "96G");
        assert_eq!(config.container_name(), "env-name");
        assert_eq!(config.storage_directory(), root.join("state/storage"));
        assert_eq!(config.shared_directory(), root.join("state/shared"));
        assert_eq!(config.oem_directory(), root.join("state/oem"));
        assert_eq!(config.golden_directory(), root.join("state/golden"));
        assert_eq!(config.web_port().get(), 18006);
        assert_eq!(config.rdp_port().get(), 13389);
        assert_eq!(config.readiness_timeout(), Duration::from_secs(30));
        assert_eq!(config.release_test_timeout(), Duration::from_secs(90));
    }

    #[test]
    fn zero_numeric_configuration_is_rejected() {
        let error = DockurConfig::resolve_from_sources(
            &configuration_root(),
            None,
            [("WINVM_RS_CPUS", "0".to_owned())],
        )
        .unwrap_err();

        assert!(error.to_string().contains("WINVM_RS_CPUS"));
        assert!(error.to_string().contains("non-zero"));
    }

    #[test]
    fn broad_or_overlapping_state_directories_are_rejected() {
        let root = configuration_root();
        let broad = DockurConfig::resolve_from_sources(
            &root,
            None,
            [("WINVM_RS_STORAGE_DIR", "/".to_owned())],
        )
        .unwrap_err();
        assert!(broad.to_string().contains("storage_dir"));

        let overlap = DockurConfig::resolve_from_sources(
            &root,
            None,
            [("WINVM_RS_GOLDEN_DIR", ".winvm-rs/storage/golden".to_owned())],
        )
        .unwrap_err();
        assert!(overlap.to_string().contains("overlaps"));
    }

    #[test]
    fn relative_and_absolute_aliases_cannot_evade_overlap_validation() {
        let root = configuration_root();
        let absolute_nested_golden = root.join(".winvm-rs/storage/golden");

        let error = DockurConfig::resolve_from_sources(
            &root,
            None,
            [(
                "WINVM_RS_GOLDEN_DIR",
                absolute_nested_golden.display().to_string(),
            )],
        )
        .unwrap_err();

        assert!(error.to_string().contains("overlaps"));
    }
}
