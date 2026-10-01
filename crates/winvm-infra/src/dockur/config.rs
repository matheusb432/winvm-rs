use std::{
    env, fs,
    net::Ipv4Addr,
    num::NonZeroU16,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

const IMAGE: &str =
    "dockurr/windows@sha256:3633f055f31aadf76bb650b1ca86897ab45b76ad8eb2cf81e86389ace5eb45ac";

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) container: String,
    pub(super) image: String,
    pub(super) version: String,
    pub(super) ram: String,
    pub(super) cpus: NonZeroU16,
    pub(super) disk: String,
    pub(super) bind: Ipv4Addr,
    pub(super) web_port: NonZeroU16,
    pub(super) rdp_port: NonZeroU16,
    publish: Vec<PortMapping>,
    pub(super) readiness_timeout: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            container: "winvm-rs".into(),
            image: IMAGE.into(),
            version: "11l".into(),
            ram: "4G".into(),
            cpus: NonZeroU16::MIN.saturating_add(1),
            disk: "64G".into(),
            bind: Ipv4Addr::LOCALHOST,
            web_port: NonZeroU16::MIN.saturating_add(8005),
            rdp_port: NonZeroU16::MIN.saturating_add(3388),
            publish: Vec::new(),
            readiness_timeout: 300,
        }
    }
}

pub struct DockurConfig {
    pub(super) home: PathBuf,
    pub(super) settings: Settings,
}

impl DockurConfig {
    pub fn resolve(home: Option<PathBuf>) -> Result<Self> {
        let home = home
            .or_else(|| env::var_os("WINVM_RS_HOME").map(PathBuf::from))
            .or_else(|| env::var_os("XDG_DATA_HOME").map(|p| PathBuf::from(p).join("winvm-rs")))
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share/winvm-rs")))
            .context("set --home or WINVM_RS_HOME to an absolute data directory")?;
        Self::read(home)
    }

    pub fn read(home: PathBuf) -> Result<Self> {
        ensure!(
            home.is_absolute() && home.parent().is_some(),
            "VM home must be an absolute directory below the filesystem root"
        );
        ensure!(
            !home
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
            "VM home cannot contain .."
        );
        let path = home.join("config.toml");
        let settings = match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Settings>(&text)
                .with_context(|| format!("invalid {}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        };
        settings.validate()?;
        Ok(Self { home, settings })
    }

    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    #[must_use]
    pub fn console_address(&self) -> std::net::SocketAddrV4 {
        let address = if self.settings.bind.is_unspecified() {
            Ipv4Addr::LOCALHOST
        } else {
            self.settings.bind
        };
        std::net::SocketAddrV4::new(address, self.settings.web_port.get())
    }

    pub(super) fn readiness_timeout(&self) -> Duration {
        Duration::from_secs(self.settings.readiness_timeout)
    }
}

impl Settings {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.container.is_empty()
                && self.container.len() <= 128
                && self
                    .container
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                && self.container.as_bytes()[0].is_ascii_alphanumeric(),
            "invalid container name"
        );
        ensure!(
            !self.image.is_empty()
                && !self.image.starts_with('-')
                && !self.image.contains(char::is_whitespace),
            "invalid Docker image reference"
        );
        ensure!(
            !self.version.is_empty() && !self.version.contains(['\n', '\0']),
            "invalid Windows version"
        );
        for (name, value) in [("ram", &self.ram), ("disk", &self.disk)] {
            let number = value
                .strip_suffix(['M', 'G', 'T'])
                .context("sizes must use M, G, or T, for example 4G")?;
            ensure!(
                number.parse::<u32>().is_ok_and(|n| n > 0),
                "invalid {name} size: {value}"
            );
        }
        ensure!(
            self.web_port != self.rdp_port,
            "web_port and rdp_port must differ"
        );
        ensure!(
            (1..=7200).contains(&self.readiness_timeout),
            "readiness_timeout must be between 1 and 7200 seconds"
        );
        for mapping in &self.publish {
            ensure!(
                mapping.host_port != self.web_port && mapping.host_port != self.rdp_port,
                "publish conflicts with a VM control port: {}",
                mapping.host_port
            );
        }
        Ok(())
    }

    pub(super) fn port_mappings(&self) -> Vec<String> {
        self.publish
            .iter()
            .map(|mapping| {
                let address = mapping.address.unwrap_or(self.bind);
                let protocol = match mapping.protocol {
                    PortProtocol::Tcp => "tcp",
                    PortProtocol::Udp => "udp",
                };
                format!(
                    "{address}:{}:{}/{protocol}",
                    mapping.host_port, mapping.guest_port
                )
            })
            .collect()
    }
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
struct PortMapping {
    address: Option<Ipv4Addr>,
    host_port: NonZeroU16,
    guest_port: NonZeroU16,
    protocol: PortProtocol,
}

#[derive(Debug)]
enum PortProtocol {
    Tcp,
    Udp,
}

impl TryFrom<String> for PortMapping {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        let (ports, protocol) = value.split_once('/').unwrap_or((&value, "tcp"));
        let protocol = match protocol {
            "tcp" => PortProtocol::Tcp,
            "udp" => PortProtocol::Udp,
            _ => anyhow::bail!("invalid protocol in publish: {value}"),
        };
        let fields: Vec<_> = ports.split(':').collect();
        let (address, host, guest) = match fields.as_slice() {
            [host, guest] => (None, *host, *guest),
            [address, host, guest] => (
                Some(
                    address
                        .parse::<Ipv4Addr>()
                        .context("publish addresses must be IPv4")?,
                ),
                *host,
                *guest,
            ),
            _ => anyhow::bail!("publish must be [IPv4:]host-port:guest-port[/tcp|udp]: {value}"),
        };
        Ok(Self {
            address,
            host_port: host.parse().context("invalid published host port")?,
            guest_port: guest.parse().context("invalid published guest port")?,
            protocol,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_configuration_fails_before_docker_or_storage_changes() {
        let dir = tempfile::tempdir().unwrap();
        for text in [
            "cpus = 0",
            "ram = 'lots'",
            "unknown = true",
            "web_port = 3389",
            "publish = ['8006:80']",
            "publish = ['3389:80/udp']",
            "publish = ['8080:80/sctp']",
            "publish = ['0:80']",
            "publish = ['8080:65536']",
            "publish = ['::1:8080:80']",
            "publish = ['8080']",
        ] {
            fs::write(dir.path().join("config.toml"), text).unwrap();
            assert!(DockurConfig::read(dir.path().to_owned()).is_err(), "{text}");
        }
        assert!(!dir.path().join("states").exists());
    }

    #[test]
    fn service_ports_bind_to_loopback_unless_explicitly_exposed() {
        let settings: Settings =
            toml::from_str("publish = ['8080:3000', '0.0.0.0:9000:9000/udp']").unwrap();
        assert_eq!(
            settings.port_mappings(),
            ["127.0.0.1:8080:3000/tcp", "0.0.0.0:9000:9000/udp"]
        );
    }
}
