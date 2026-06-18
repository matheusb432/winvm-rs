use std::{io, path::PathBuf, process::Command};

use super::Dockur;
use crate::provider::ProviderError;

pub(super) trait DockerRunner {
    fn run(&self, args: &[String]) -> io::Result<CommandOutput>;
}

pub(super) struct SystemDocker;

impl DockerRunner for SystemDocker {
    fn run(&self, args: &[String]) -> io::Result<CommandOutput> {
        let output = Command::new("docker").args(args).output()?;
        Ok(CommandOutput {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct CommandOutput {
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

impl CommandOutput {
    fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerInspect {
    state: DockerState,
    #[serde(default)]
    mounts: Vec<DockerMount>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct DockerState {
    pub(super) status: String,
    pub(super) running: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerMount {
    source: PathBuf,
    destination: String,
}

impl Dockur {
    pub(super) fn docker(&self, args: Vec<String>) -> Result<CommandOutput, ProviderError> {
        let output = self.docker_raw(&args)?;
        if output.success() {
            Ok(output)
        } else {
            Err(ProviderError::Backend(command_failure(&args, &output)))
        }
    }

    fn docker_raw(&self, args: &[String]) -> Result<CommandOutput, ProviderError> {
        self.docker.run(args).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                ProviderError::BackendUnavailable("docker".to_owned())
            } else {
                ProviderError::Backend(format!("failed to run docker: {err}"))
            }
        })
    }

    pub(super) fn container_state(&self) -> Result<Option<DockerState>, ProviderError> {
        Ok(self.container_inspect()?.map(|container| container.state))
    }

    fn container_inspect(&self) -> Result<Option<DockerInspect>, ProviderError> {
        let args = vec![
            "inspect".to_owned(),
            "--type".to_owned(),
            "container".to_owned(),
            self.config.name.clone(),
        ];
        let output = self.docker_raw(&args)?;
        if !output.success() {
            if is_missing_container(&output) {
                return Ok(None);
            }
            return Err(ProviderError::Backend(command_failure(&args, &output)));
        }

        let mut inspect: Vec<DockerInspect> =
            serde_json::from_str(&output.stdout).map_err(|err| {
                ProviderError::Backend(format!("failed to parse docker inspect output: {err}"))
            })?;
        Ok(inspect.pop())
    }

    pub(super) fn container_shared_dir(&self) -> Option<PathBuf> {
        self.container_inspect()
            .ok()
            .flatten()?
            .mounts
            .into_iter()
            .find(|mount| mount.destination == "/shared")
            .map(|mount| mount.source)
    }
}

fn is_missing_container(output: &CommandOutput) -> bool {
    output.stderr.contains("No such object")
        || output.stderr.contains("No such container")
        || output.stdout.contains("No such object")
        || output.stdout.contains("No such container")
}

fn command_failure(args: &[String], output: &CommandOutput) -> String {
    let detail = if output.stderr.trim().is_empty() {
        output.stdout.trim()
    } else {
        output.stderr.trim()
    };
    format!(
        "docker {} exited {:?}: {detail}",
        args.join(" "),
        output.code
    )
}
