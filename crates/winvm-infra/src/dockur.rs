use std::{fs::OpenOptions, time::Duration};

use anyhow::{Context, Result, ensure};
use winvm_application::{
    error::Error,
    guest::{GuestClient, JobId, JobInfo, JobLogs, request::GuestRequest},
    vm::{PowerState, VmClient, VmStatus},
};

mod config;
mod docker;
mod filesystem;
mod guest;
mod states;

pub use config::DockurConfig;

pub struct Dockur {
    config: DockurConfig,
}

impl Dockur {
    #[must_use]
    pub const fn new(config: DockurConfig) -> Self {
        Self { config }
    }

    #[must_use]
    pub fn viewer(&self) -> String {
        format!("http://{}", self.config.console_address())
    }

    fn start_vm(&self) -> Result<()> {
        let _lock = filesystem::lock(&self.config.home)?;
        let state = self.current()?;
        if let Some(container) = self.container()? {
            let expected = self.state_path(&state).join("storage");
            ensure!(
                container
                    .mounts
                    .iter()
                    .any(|mount| mount.destination == "/storage" && mount.source == expected),
                "container storage does not match selected state {state}; stop it before selecting a state"
            );
            if container.state.running {
                return Ok(());
            }
            self.detach_container()?;
        }
        Self::require_unmounted(&self.state_path(&state).join("storage"))?;
        OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
            .context("KVM acceleration unavailable: cannot open /dev/kvm")?;
        self.prepare_boot()?;
        Self::docker(&self.create_arguments(&state)?)?;
        Ok(())
    }

    fn stop_vm(&self) -> Result<()> {
        let _lock = filesystem::lock(&self.config.home)?;
        if self.power()? == PowerState::Running {
            Self::docker(&[
                "stop".into(),
                "--timeout=120".into(),
                self.config.settings.container.clone(),
            ])?;
        }
        Ok(())
    }
}

impl VmClient for Dockur {
    fn status(&self) -> Result<VmStatus, Error> {
        let power = self.power().map_err(backend_error)?;
        let state = self.selected().map_err(backend_error)?;
        let guest_ready = power == PowerState::Running
            && state.is_some()
            && self.is_ready(false).map_err(backend_error)?;
        Ok(VmStatus {
            state,
            power,
            guest_ready,
            viewer: self.viewer(),
        })
    }

    fn start(&self) -> Result<(), Error> {
        self.start_vm().map_err(backend_error)
    }
    fn stop(&self) -> Result<(), Error> {
        self.stop_vm().map_err(backend_error)
    }
    fn viewer(&self) -> String {
        self.viewer()
    }
}

impl GuestClient for Dockur {
    fn guest_ready(&self, elevated: bool) -> Result<bool, Error> {
        if !self.connect_share().map_err(backend_error)? {
            return Ok(false);
        }
        self.is_ready(elevated).map_err(backend_error)
    }
    fn readiness_timeout(&self) -> Duration {
        self.config.readiness_timeout()
    }
    fn submit(&self, request: &GuestRequest) -> Result<JobId, Error> {
        self.submit_job(request).map_err(backend_error)
    }
    fn job(&self, id: &JobId) -> Result<JobInfo, Error> {
        self.inspect_job(id).map_err(backend_error)
    }
    fn jobs(&self) -> Result<Vec<JobInfo>, Error> {
        self.list_jobs().map_err(backend_error)
    }
    fn logs(&self, id: &JobId, tail: u64) -> Result<JobLogs, Error> {
        self.read_job_logs(id, tail).map_err(backend_error)
    }
    fn cancel(&self, id: &JobId) -> Result<(), Error> {
        self.cancel_job(id).map_err(backend_error)
    }
    fn finish_transfer(&self, id: &JobId, request: &GuestRequest) -> Result<(), Error> {
        self.collect_transfer(id, request).map_err(backend_error)
    }
    fn prepare_guest(&self) -> Result<String, Error> {
        self.stage_guest_setup().map_err(backend_error)
    }
}

fn backend_error(error: anyhow::Error) -> Error {
    Error::Backend(error.into_boxed_dyn_error())
}
