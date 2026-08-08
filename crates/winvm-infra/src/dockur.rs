use std::{
    fs,
    net::{SocketAddr, TcpStream},
};

use winvm_application::vm::vm_client::{
    GuestTestResult, ReleaseArtifact, ViewerUrl, VmAcceleration, VmClient, VmClientError,
    VmContainerState, VmStorageObservation,
};

use self::{
    docker::{DockerRunner, SystemDocker},
    filesystem::copy_directory,
};

mod config;
mod docker;
mod filesystem;
mod guest;

pub use config::{DockurConfig, ResolveDockurConfigError};

const IMAGE: &str = "docker.io/dockurr/windows";
const STOP_TIMEOUT_SECONDS: &str = "120";
const JOB_DIRECTORY: &str = "winvm-rs";

pub struct Dockur {
    config: DockurConfig,
    docker: Box<dyn DockerRunner>,
}

impl Dockur {
    #[must_use]
    pub fn new(config: DockurConfig) -> Self {
        Self::with_runner(config, SystemDocker)
    }

    fn with_runner(config: DockurConfig, docker: impl DockerRunner + 'static) -> Self {
        Self {
            config,
            docker: Box::new(docker),
        }
    }

    fn prepare_host_directories(&self) -> Result<(), VmClientError> {
        for path in [
            self.config.storage_directory(),
            self.config.shared_directory(),
            self.config.oem_directory(),
        ] {
            fs::create_dir_all(path).map_err(|source| VmClientError::FileSystem {
                action: "create",
                path: path.to_path_buf(),
                source,
            })?;
        }
        self.write_oem_runner()
    }

    fn create_arguments(&self) -> Vec<String> {
        vec![
            "run".to_owned(),
            "--detach".to_owned(),
            "--name".to_owned(),
            self.config.container_name().to_owned(),
            "--device".to_owned(),
            self.config.kvm_path().display().to_string(),
            "--device".to_owned(),
            "/dev/net/tun".to_owned(),
            "--cap-add".to_owned(),
            "NET_ADMIN".to_owned(),
            "-p".to_owned(),
            format!("{}:8006", self.config.web_port()),
            "-p".to_owned(),
            format!("{}:3389/tcp", self.config.rdp_port()),
            "-p".to_owned(),
            format!("{}:3389/udp", self.config.rdp_port()),
            "-e".to_owned(),
            format!("VERSION={}", self.config.version()),
            "-e".to_owned(),
            format!("RAM_SIZE={}", self.config.ram_size()),
            "-e".to_owned(),
            format!("CPU_CORES={}", self.config.cpu_count()),
            "-e".to_owned(),
            format!("DISK_SIZE={}", self.config.disk_size()),
            "-v".to_owned(),
            format!("{}:/storage", self.config.storage_directory().display()),
            "-v".to_owned(),
            format!("{}:/shared", self.config.shared_directory().display()),
            "-v".to_owned(),
            format!("{}:/oem", self.config.oem_directory().display()),
            "--stop-timeout".to_owned(),
            STOP_TIMEOUT_SECONDS.to_owned(),
            IMAGE.to_owned(),
        ]
    }

    fn probe_guest_readiness(&self) -> bool {
        let address = SocketAddr::from(([127, 0, 0, 1], self.config.rdp_port().get()));
        TcpStream::connect_timeout(&address, std::time::Duration::from_millis(250)).is_ok()
    }
}

impl VmClient for Dockur {
    fn acceleration(&self) -> VmAcceleration {
        if self.config.kvm_path().exists() {
            VmAcceleration::Available
        } else {
            VmAcceleration::Unavailable {
                path: self.config.kvm_path().to_path_buf(),
            }
        }
    }

    fn inspect(&self) -> Result<VmContainerState, VmClientError> {
        let Some(state) = self.container_state()? else {
            return Ok(VmContainerState::NotCreated);
        };
        if state.running {
            return Ok(VmContainerState::Running);
        }
        match state.status.as_str() {
            "created" | "exited" => Ok(VmContainerState::Stopped),
            _ => Ok(VmContainerState::Unknown),
        }
    }

    fn guest_is_ready(&self) -> bool {
        self.probe_guest_readiness()
    }

    fn provision(&self) -> Result<(), VmClientError> {
        self.prepare_host_directories()?;
        self.docker(&self.create_arguments())?;
        Ok(())
    }

    fn start(&self) -> Result<(), VmClientError> {
        self.docker(&["start".to_owned(), self.config.container_name().to_owned()])?;
        Ok(())
    }

    fn stop(&self) -> Result<(), VmClientError> {
        self.docker(&[
            "stop".to_owned(),
            "--time".to_owned(),
            STOP_TIMEOUT_SECONDS.to_owned(),
            self.config.container_name().to_owned(),
        ])?;
        Ok(())
    }

    fn configured_shared_directory(&self) -> &std::path::Path {
        self.config.shared_directory()
    }

    fn discover_shared_directory(&self) -> Result<Option<std::path::PathBuf>, VmClientError> {
        self.discover_container_shared_directory()
    }

    fn storage_observation(&self) -> VmStorageObservation {
        VmStorageObservation::new(
            self.config.storage_directory().to_path_buf(),
            self.config.storage_directory().is_dir(),
            self.config.golden_directory().is_dir(),
        )
    }

    fn seed_golden_storage(&self) -> Result<(), VmClientError> {
        copy_directory(
            self.config.storage_directory(),
            self.config.golden_directory(),
        )
    }

    fn restore_golden_storage(&self) -> Result<(), VmClientError> {
        if self.config.storage_directory().exists() {
            fs::remove_dir_all(self.config.storage_directory()).map_err(|source| {
                VmClientError::FileSystem {
                    action: "remove",
                    path: self.config.storage_directory().to_path_buf(),
                    source,
                }
            })?;
        }
        copy_directory(
            self.config.golden_directory(),
            self.config.storage_directory(),
        )
    }

    fn stage_release_artifact(&self, artifact: &ReleaseArtifact) -> Result<(), VmClientError> {
        self.stage_artifact(artifact)
    }

    fn read_release_test_result(&self) -> Result<Option<GuestTestResult>, VmClientError> {
        self.read_test_result()
    }

    fn readiness_timeout(&self) -> std::time::Duration {
        self.config.readiness_timeout()
    }

    fn release_test_timeout(&self) -> std::time::Duration {
        self.config.release_test_timeout()
    }

    fn viewer_url(&self) -> ViewerUrl {
        ViewerUrl::localhost(self.config.web_port().get())
    }
}

#[cfg(test)]
mod tests;
