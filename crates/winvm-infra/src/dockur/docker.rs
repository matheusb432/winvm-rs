use std::{io, path::PathBuf, process::Command};

use serde::Deserialize;
use winvm_application::vm::vm_client::VmClientError;

use super::Dockur;

pub(super) trait DockerRunner: Send + Sync {
    fn run(&self, arguments: &[String]) -> io::Result<CommandOutput>;
}

pub(super) struct SystemDocker;

impl DockerRunner for SystemDocker {
    fn run(&self, arguments: &[String]) -> io::Result<CommandOutput> {
        let output = Command::new("docker").args(arguments).output()?;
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
    fn is_success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerInspect {
    state: DockerState,
    #[serde(default)]
    mounts: Vec<DockerMount>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct DockerState {
    pub(super) status: String,
    pub(super) running: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerMount {
    source: PathBuf,
    destination: String,
}

impl Dockur {
    pub(super) fn docker(&self, arguments: &[String]) -> Result<CommandOutput, VmClientError> {
        let output = self.docker_raw(arguments)?;
        if output.is_success() {
            Ok(output)
        } else {
            Err(VmClientError::Command {
                message: command_failure(arguments, &output),
            })
        }
    }

    fn docker_raw(&self, arguments: &[String]) -> Result<CommandOutput, VmClientError> {
        self.docker.run(arguments).map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                VmClientError::ToolUnavailable {
                    tool: "docker",
                    source,
                }
            } else {
                VmClientError::Command {
                    message: format!("failed to run docker: {source}"),
                }
            }
        })
    }

    pub(super) fn container_state(&self) -> Result<Option<DockerState>, VmClientError> {
        Ok(self.container_inspect()?.map(|container| container.state))
    }

    fn container_inspect(&self) -> Result<Option<DockerInspect>, VmClientError> {
        let arguments = vec![
            "inspect".to_owned(),
            "--type".to_owned(),
            "container".to_owned(),
            self.config.container_name().to_owned(),
        ];
        let output = self.docker_raw(&arguments)?;
        if !output.is_success() {
            if is_missing_container(&output) {
                return Ok(None);
            }
            return Err(VmClientError::Command {
                message: command_failure(&arguments, &output),
            });
        }

        let inspections: Vec<DockerInspect> =
            serde_json::from_str(&output.stdout).map_err(|source| VmClientError::Command {
                message: format!("failed to parse docker inspect output: {source}"),
            })?;
        let mut inspections = inspections.into_iter();
        let Some(inspection) = inspections.next() else {
            return Err(VmClientError::Command {
                message: "docker inspect returned no containers".to_owned(),
            });
        };
        if inspections.next().is_some() {
            return Err(VmClientError::Command {
                message: "docker inspect returned multiple containers for one name".to_owned(),
            });
        }
        Ok(Some(inspection))
    }

    pub(super) fn discover_container_shared_directory(
        &self,
    ) -> Result<Option<PathBuf>, VmClientError> {
        let Some(container) = self.container_inspect()? else {
            return Ok(None);
        };
        Ok(container
            .mounts
            .into_iter()
            .find(|mount| mount.destination == "/shared")
            .map(|mount| mount.source))
    }
}

fn is_missing_container(output: &CommandOutput) -> bool {
    output.stderr.contains("No such object")
        || output.stderr.contains("No such container")
        || output.stdout.contains("No such object")
        || output.stdout.contains("No such container")
}

fn command_failure(arguments: &[String], output: &CommandOutput) -> String {
    let detail = if output.stderr.trim().is_empty() {
        output.stdout.trim()
    } else {
        output.stderr.trim()
    };
    format!(
        "docker {} exited {:?}: {detail}",
        arguments.join(" "),
        output.code
    )
}
