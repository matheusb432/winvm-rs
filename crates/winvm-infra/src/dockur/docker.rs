use std::{collections::BTreeMap, env, path::PathBuf, process::Command, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use winvm_application::vm::PowerState;

use super::{
    Dockur,
    filesystem::{self, Output},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Container {
    pub(super) state: ContainerState,
    pub(super) mounts: Vec<Mount>,
    config: ContainerConfig,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct ContainerState {
    pub(super) running: bool,
    pub(super) status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Mount {
    pub(super) source: PathBuf,
    pub(super) destination: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerConfig {
    labels: Option<BTreeMap<String, String>>,
}

impl Dockur {
    pub(super) fn docker(args: &[String]) -> Result<String> {
        let output = Self::docker_raw(args)?;
        ensure!(
            output.success,
            "docker {}: {}",
            args.first().map_or("", String::as_str),
            output.stderr.trim()
        );
        Ok(output.stdout)
    }

    fn docker_raw(args: &[String]) -> Result<Output> {
        ensure!(
            cfg!(target_os = "linux"),
            "VM management requires a local Linux host with Docker and KVM"
        );
        ensure_local_engine()?;
        filesystem::run(Command::new("docker").args(args), Duration::from_secs(180))
    }

    pub(super) fn container(&self) -> Result<Option<Container>> {
        let output = Self::docker_raw(&[
            "inspect".into(),
            "--type=container".into(),
            self.config.settings.container.clone(),
        ])?;
        if !output.success {
            if output.stderr.contains("No such object")
                || output.stderr.contains("No such container")
            {
                return Ok(None);
            }
            anyhow::bail!("docker inspect: {}", output.stderr.trim());
        }
        let mut containers: Vec<Container> =
            serde_json::from_str(&output.stdout).context("invalid docker inspect response")?;
        ensure!(
            containers.len() == 1,
            "docker inspect must return exactly one container"
        );
        let container = containers.pop().context("missing container")?;
        let owner = container
            .config
            .labels
            .as_ref()
            .and_then(|labels| labels.get("io.winvm-rs.home"));
        ensure!(
            owner.is_some_and(|owner| owner == &self.config.home.to_string_lossy()),
            "container {} belongs to another home or an older winvm-rs; preserve its storage and use a different container name in config.toml before importing it",
            self.config.settings.container
        );
        Ok(Some(container))
    }

    pub(super) fn power(&self) -> Result<PowerState> {
        self.container()?
            .map_or(Ok(PowerState::Absent), |container| {
                match container.state.status.as_str() {
                    "running" => Ok(PowerState::Running),
                    "created" | "exited" => Ok(PowerState::Stopped),
                    state => anyhow::bail!(
                        "container is {state}; resolve it with Docker before changing disk states"
                    ),
                }
            })
    }

    pub(super) fn require_stopped(&self) -> Result<()> {
        ensure!(
            self.power()? != PowerState::Running,
            "stop the VM with `down` before cloning, switching, resetting, or removing states"
        );
        Ok(())
    }

    pub(super) fn detach_container(&self) -> Result<()> {
        self.require_stopped()?;
        if self.container()?.is_some() {
            Self::docker(&["rm".into(), self.config.settings.container.clone()])?;
        }
        Ok(())
    }

    pub(super) fn require_unmounted(path: &std::path::Path) -> Result<()> {
        let ids = Self::docker(&["ps".into(), "--all".into(), "--quiet".into()])?;
        if ids.trim().is_empty() {
            return Ok(());
        }
        let args = std::iter::once("inspect".to_owned())
            .chain(ids.split_whitespace().map(str::to_owned))
            .collect::<Vec<_>>();
        let containers: Vec<Container> = serde_json::from_str(&Self::docker(&args)?)?;
        for container in containers {
            ensure!(
                !container.state.running
                    || !container
                        .mounts
                        .iter()
                        .any(|mount| path.starts_with(&mount.source)
                            || mount.source.starts_with(path)),
                "{} is mounted by a running container; stop that container before copying or replacing the disk",
                path.display()
            );
        }
        Ok(())
    }

    pub(super) fn create_arguments(
        &self,
        state: &winvm_application::states::StateName,
    ) -> Result<Vec<String>> {
        let settings = &self.config.settings;
        let root = self.state_path(state);
        let mut args = vec![
            "run".into(),
            "--detach".into(),
            "--name".into(),
            settings.container.clone(),
            "--label".into(),
            format!("io.winvm-rs.home={}", self.config.home.display()),
            "--label".into(),
            format!("io.winvm-rs.state={state}"),
            "--device=/dev/kvm".into(),
            "--device=/dev/net/tun".into(),
            "--cap-add=NET_ADMIN".into(),
            "--stop-timeout=120".into(),
        ];
        for mapping in [
            format!("{}:{}:8006/tcp", settings.bind, settings.web_port),
            format!("{}:{}:3389/tcp", settings.bind, settings.rdp_port),
            format!("{}:{}:3389/udp", settings.bind, settings.rdp_port),
        ]
        .into_iter()
        .chain(settings.port_mappings()?)
        {
            args.extend(["--publish".into(), mapping]);
        }
        for (key, value) in [
            ("VERSION", settings.version.clone()),
            ("RAM_SIZE", settings.ram.clone()),
            ("CPU_CORES", settings.cpus.to_string()),
            ("DISK_SIZE", settings.disk.clone()),
            ("USERNAME", "winvm-admin".into()),
            ("PASSWORD", std::fs::read_to_string(root.join("key"))?),
        ] {
            args.extend(["--env".into(), format!("{key}={value}")]);
        }
        for (directory, target) in [
            ("storage", "/storage"),
            ("shared", "/shared"),
            ("oem", "/oem"),
        ] {
            let source = root.join(directory);
            ensure!(
                !source.to_string_lossy().contains(','),
                "VM home cannot contain commas (Docker mount syntax)"
            );
            args.extend([
                "--mount".into(),
                format!("type=bind,source={},target={target}", source.display()),
            ]);
        }
        args.push(settings.image.clone());
        Ok(args)
    }
}

fn ensure_local_engine() -> Result<()> {
    let host = if env::var_os("DOCKER_CONTEXT").is_none() {
        env::var("DOCKER_HOST").ok()
    } else {
        None
    };
    let host = host.map_or_else(context_host, Ok)?;
    ensure!(
        host.starts_with("unix:///"),
        "remote Docker endpoints are unsupported: select a local Unix socket context"
    );
    Ok(())
}

fn context_host() -> Result<String> {
    let output = filesystem::run(
        Command::new("docker").args([
            "context",
            "inspect",
            "--format",
            "{{json .Endpoints.docker.Host}}",
        ]),
        Duration::from_secs(10),
    )?;
    ensure!(
        output.success,
        "docker context inspect: {}",
        output.stderr.trim()
    );
    serde_json::from_str::<String>(output.stdout.trim())
        .context("Docker context did not provide a local endpoint")
}
