use std::{
    fs,
    net::{SocketAddr, TcpStream},
    thread,
    time::Instant,
};

use winvm_application::vm::{
    ExternalError, VmStatus,
    create_vm::{CreateVmError, VmCreator},
    get_vm_status::VmStatusReader,
    open_vm::{ViewerUrl, VmViewer},
    send_files::{FileSender, SendFiles, SendFilesError, SendFilesOk},
    start_vm::{StartVmError, VmStarter},
    stop_vm::{StopVmError, VmStopper},
    test_release::{ReleaseArtifactPath, ReleaseTestEnvironment, TestReleaseError},
};

use self::{
    docker::{DockerRunner, SystemDocker},
    filesystem::copy_directory,
};

mod config;
mod docker;
mod filesystem;
mod guest;
mod send_files;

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

    fn kvm_is_available(&self) -> bool {
        self.config.kvm_path().exists()
    }

    fn prepare_host_directories(&self) -> Result<(), ExternalError> {
        for path in [
            self.config.storage_directory(),
            self.config.shared_directory(),
            self.config.oem_directory(),
        ] {
            fs::create_dir_all(path).map_err(|source| ExternalError::FileSystem {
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

    fn guest_is_ready(&self) -> bool {
        let address = SocketAddr::from(([127, 0, 0, 1], self.config.rdp_port().get()));
        TcpStream::connect_timeout(&address, std::time::Duration::from_millis(250)).is_ok()
    }

    fn stop_for_release_test(&self) -> Result<(), TestReleaseError> {
        let Some(state) = self.container_state()? else {
            return Err(TestReleaseError::VmNotCreated);
        };
        if state.running {
            self.docker(&[
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECONDS.to_owned(),
                self.config.container_name().to_owned(),
            ])?;
        }
        Ok(())
    }

    fn ensure_golden_storage(&self) -> Result<(), TestReleaseError> {
        if self.config.golden_directory().exists() {
            return Ok(());
        }
        if !self.config.storage_directory().is_dir() {
            return Err(TestReleaseError::StorageNotReady {
                path: self.config.storage_directory().to_path_buf(),
            });
        }
        copy_directory(
            self.config.storage_directory(),
            self.config.golden_directory(),
        )
        .map_err(|error| TestReleaseError::External(error.into_external()))
    }

    fn reset_storage_from_golden(&self) -> Result<(), TestReleaseError> {
        if self.config.storage_directory().exists() {
            fs::remove_dir_all(self.config.storage_directory()).map_err(|source| {
                ExternalError::FileSystem {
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
        .map_err(|error| TestReleaseError::External(error.into_external()))
    }

    fn wait_until_ready(&self) -> Result<(), TestReleaseError> {
        let timeout = self.config.readiness_timeout();
        let deadline = Instant::now() + timeout;
        loop {
            if self.get_vm_status()? == VmStatus::Running {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(TestReleaseError::Timeout {
                    message: format!(
                        "Windows guest did not become RDP-ready within {} seconds",
                        timeout.as_secs()
                    ),
                });
            }
            thread::sleep(
                deadline
                    .saturating_duration_since(now)
                    .min(std::time::Duration::from_secs(2)),
            );
        }
    }
}

impl VmCreator for Dockur {
    fn create_vm(&self) -> Result<(), CreateVmError> {
        if !self.kvm_is_available() {
            return Err(CreateVmError::KvmUnavailable {
                path: self.config.kvm_path().to_path_buf(),
            });
        }
        if self.container_state()?.is_some() {
            return Err(CreateVmError::AlreadyExists);
        }
        self.prepare_host_directories()?;
        self.docker(&self.create_arguments())?;
        Ok(())
    }
}

impl VmStarter for Dockur {
    fn start_vm(&self) -> Result<(), StartVmError> {
        if !self.kvm_is_available() {
            return Err(StartVmError::KvmUnavailable {
                path: self.config.kvm_path().to_path_buf(),
            });
        }
        let Some(state) = self.container_state()? else {
            return Err(StartVmError::NotCreated);
        };
        if !state.running {
            self.docker(&["start".to_owned(), self.config.container_name().to_owned()])?;
        }
        Ok(())
    }
}

impl VmStopper for Dockur {
    fn stop_vm(&self) -> Result<(), StopVmError> {
        let Some(state) = self.container_state()? else {
            return Err(StopVmError::NotCreated);
        };
        if state.running {
            self.docker(&[
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECONDS.to_owned(),
                self.config.container_name().to_owned(),
            ])?;
        }
        Ok(())
    }
}

impl VmStatusReader for Dockur {
    fn get_vm_status(&self) -> Result<VmStatus, ExternalError> {
        let Some(state) = self.container_state()? else {
            return Ok(VmStatus::NotCreated);
        };
        if state.running {
            return if self.guest_is_ready() {
                Ok(VmStatus::Running)
            } else {
                Ok(VmStatus::Provisioning)
            };
        }
        match state.status.as_str() {
            "created" | "exited" => Ok(VmStatus::Stopped),
            _ => Ok(VmStatus::Unknown),
        }
    }
}

impl ReleaseTestEnvironment for Dockur {
    fn validate_release_artifact(
        &self,
        artifact: &ReleaseArtifactPath,
    ) -> Result<(), TestReleaseError> {
        if !artifact.as_path().is_file() {
            return Err(TestReleaseError::ArtifactNotFound {
                path: artifact.as_path().to_path_buf(),
            });
        }
        Ok(())
    }

    fn validate_release_test_host(&self) -> Result<(), TestReleaseError> {
        if !self.kvm_is_available() {
            return Err(TestReleaseError::KvmUnavailable {
                path: self.config.kvm_path().to_path_buf(),
            });
        }
        Ok(())
    }

    fn ensure_release_test_vm_exists(&self) -> Result<(), TestReleaseError> {
        if self.container_state()?.is_none() {
            return Err(TestReleaseError::VmNotCreated);
        }
        Ok(())
    }

    fn stop_release_test_vm(&self) -> Result<(), TestReleaseError> {
        self.stop_for_release_test()
    }

    fn reset_release_test_storage(&self) -> Result<(), TestReleaseError> {
        self.ensure_golden_storage()?;
        self.reset_storage_from_golden()
    }

    fn start_release_test_vm(&self) -> Result<(), TestReleaseError> {
        self.start_vm().map_err(|error| match error {
            StartVmError::KvmUnavailable { path } => TestReleaseError::KvmUnavailable { path },
            StartVmError::NotCreated => TestReleaseError::VmNotCreated,
            StartVmError::External(error) => TestReleaseError::External(error),
        })
    }

    fn wait_for_release_test_vm(&self) -> Result<(), TestReleaseError> {
        self.wait_until_ready()
    }

    fn stage_release_artifact(
        &self,
        artifact: &ReleaseArtifactPath,
    ) -> Result<(), TestReleaseError> {
        self.stage_artifact(artifact)
    }

    fn wait_for_release_test_result(&self) -> Result<(), TestReleaseError> {
        self.wait_for_test_result()
    }
}

impl FileSender for Dockur {
    fn send_files(&self, request: SendFiles) -> Result<SendFilesOk, SendFilesError> {
        self.send_files_to_shared_directory(request)
    }
}

impl VmViewer for Dockur {
    fn viewer_url(&self) -> ViewerUrl {
        ViewerUrl::localhost(self.config.web_port().get())
    }
}

#[cfg(test)]
mod tests;
