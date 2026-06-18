//! dockur/windows adapter (ADR-0001) — drives `docker run/start/stop/inspect`.
//!
//! [`VmConfig`] maps onto dockur env vars: `VERSION`=version, `RAM_SIZE`=ram, `CPU_CORES`=cpus,
//! `DISK_SIZE`=disk, container name=name. `/oem/install.bat` installs the guest runner, and
//! `/shared` carries staged artifacts plus stdout/stderr/exit-code results.

use std::{
    fs,
    net::{SocketAddr, TcpStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use self::{
    docker::{DockerRunner, SystemDocker},
    host_fs::copy_dir,
};
use super::{Provider, ProviderError, SendRequest, VmConfig, VmStatus};

mod docker;
mod guest;
mod host_fs;
mod send;

const IMAGE: &str = "docker.io/dockurr/windows";
const STOP_TIMEOUT_SECS: &str = "120";
const JOB_DIR: &str = "winvm-rs";

/// The dockur/windows backend.
pub struct Dockur {
    pub(super) config: VmConfig,
    docker: Box<dyn DockerRunner>,
}

impl Dockur {
    /// Builds the adapter for a resolved [`VmConfig`].
    #[must_use]
    pub fn new(config: VmConfig) -> Self {
        Self::with_runner(config, SystemDocker)
    }

    fn with_runner(config: VmConfig, docker: impl DockerRunner + 'static) -> Self {
        Self {
            config,
            docker: Box::new(docker),
        }
    }
}

impl Dockur {
    fn ensure_kvm(&self) -> Result<(), ProviderError> {
        if self.config.kvm_path.exists() {
            Ok(())
        } else {
            Err(ProviderError::KvmUnavailable(format!(
                "{} does not exist",
                self.config.kvm_path.display()
            )))
        }
    }

    fn prepare_host_dirs(&self) -> Result<(), ProviderError> {
        for path in [
            &self.config.storage_dir,
            &self.config.shared_dir,
            &self.config.oem_dir,
        ] {
            fs::create_dir_all(path).map_err(|err| {
                ProviderError::Backend(format!("failed to create {}: {err}", path.display()))
            })?;
        }
        self.write_oem_runner()
    }

    fn create_args(&self) -> Vec<String> {
        vec![
            "run".to_owned(),
            "--detach".to_owned(),
            "--name".to_owned(),
            self.config.name.clone(),
            "--device".to_owned(),
            self.config.kvm_path.display().to_string(),
            "--device".to_owned(),
            "/dev/net/tun".to_owned(),
            "--cap-add".to_owned(),
            "NET_ADMIN".to_owned(),
            "-p".to_owned(),
            format!("{}:8006", self.config.web_port),
            "-p".to_owned(),
            format!("{}:3389/tcp", self.config.rdp_port),
            "-p".to_owned(),
            format!("{}:3389/udp", self.config.rdp_port),
            "-e".to_owned(),
            format!("VERSION={}", self.config.version.as_dockur()),
            "-e".to_owned(),
            format!("RAM_SIZE={}", self.config.ram),
            "-e".to_owned(),
            format!("CPU_CORES={}", self.config.cpus),
            "-e".to_owned(),
            format!("DISK_SIZE={}", self.config.disk),
            "-v".to_owned(),
            format!("{}:/storage", self.config.storage_dir.display()),
            "-v".to_owned(),
            format!("{}:/shared", self.config.shared_dir.display()),
            "-v".to_owned(),
            format!("{}:/oem", self.config.oem_dir.display()),
            "--stop-timeout".to_owned(),
            STOP_TIMEOUT_SECS.to_owned(),
            IMAGE.to_owned(),
        ]
    }

    fn guest_ready(&self) -> bool {
        if self.config.rdp_port == 0 {
            return false;
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], self.config.rdp_port));
        TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
    }

    fn stop_if_running(&self) -> Result<(), ProviderError> {
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if state.running {
            self.docker(vec![
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECS.to_owned(),
                self.config.name.clone(),
            ])?;
        }
        Ok(())
    }

    fn ensure_golden(&self) -> Result<(), ProviderError> {
        if self.config.golden_dir.exists() {
            return Ok(());
        }
        if !self.config.storage_dir.exists() {
            return Err(ProviderError::Backend(format!(
                "storage directory {} does not exist; run `winvm-rs create` and finish Windows setup first",
                self.config.storage_dir.display()
            )));
        }
        copy_dir(&self.config.storage_dir, &self.config.golden_dir)
    }

    fn reset_storage_from_golden(&self) -> Result<(), ProviderError> {
        if self.config.storage_dir.exists() {
            fs::remove_dir_all(&self.config.storage_dir).map_err(|err| {
                ProviderError::Backend(format!(
                    "failed to remove {}: {err}",
                    self.config.storage_dir.display()
                ))
            })?;
        }
        copy_dir(&self.config.golden_dir, &self.config.storage_dir)
    }

    fn wait_until_ready(&self) -> Result<(), ProviderError> {
        let timeout = Duration::from_secs(self.config.readiness_timeout_secs);
        let deadline = Instant::now() + timeout;
        loop {
            if self.status()? == VmStatus::Running {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(ProviderError::Timeout(format!(
                    "Windows guest did not become RDP-ready within {} seconds",
                    self.config.readiness_timeout_secs
                )));
            }
            thread::sleep(Duration::from_secs(2));
        }
    }
}

impl Provider for Dockur {
    fn create(&self) -> Result<(), ProviderError> {
        self.ensure_kvm()?;
        if self.container_state()?.is_some() {
            return Err(ProviderError::AlreadyExists);
        }
        self.prepare_host_dirs()?;
        self.docker(self.create_args())?;
        Ok(())
    }

    fn up(&self) -> Result<(), ProviderError> {
        self.ensure_kvm()?;
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if !state.running {
            self.docker(vec!["start".to_owned(), self.config.name.clone()])?;
        }
        Ok(())
    }

    fn down(&self) -> Result<(), ProviderError> {
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if state.running {
            self.docker(vec![
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECS.to_owned(),
                self.config.name.clone(),
            ])?;
        }
        Ok(())
    }

    fn status(&self) -> Result<VmStatus, ProviderError> {
        let Some(state) = self.container_state()? else {
            return Ok(VmStatus::NotCreated);
        };
        if state.running {
            if self.guest_ready() {
                Ok(VmStatus::Running)
            } else {
                Ok(VmStatus::Provisioning)
            }
        } else {
            match state.status.as_str() {
                "created" | "exited" => Ok(VmStatus::Stopped),
                _ => Ok(VmStatus::Unknown),
            }
        }
    }

    fn test(&self, artifact: &Path) -> Result<(), ProviderError> {
        if !artifact.is_file() {
            return Err(ProviderError::ArtifactNotFound(artifact.to_path_buf()));
        }
        self.ensure_kvm()?;
        if self.container_state()?.is_none() {
            return Err(ProviderError::NotCreated);
        }
        self.stop_if_running()?;
        self.ensure_golden()?;
        self.reset_storage_from_golden()?;
        self.up()?;
        self.wait_until_ready()?;
        self.stage_artifact(artifact)?;
        self.wait_for_test_result()
    }

    fn send(&self, request: SendRequest) -> Result<super::SendReport, ProviderError> {
        self.send_report(request)
    }

    fn viewer_url(&self) -> Option<String> {
        Some(format!("http://localhost:{}", self.config.web_port))
    }
}

#[cfg(test)]
mod tests;
