use std::path::PathBuf;

use thiserror::Error;

use super::ExternalError;

pub trait VmStarter {
    fn start_vm(&self) -> Result<(), StartVmError>;
}

#[derive(Debug, Error)]
pub enum StartVmError {
    #[error("KVM acceleration unavailable: {} does not exist", path.display())]
    KvmUnavailable { path: PathBuf },

    #[error("no VM exists yet; run `winvm-rs create` first")]
    NotCreated,

    #[error(transparent)]
    External(#[from] ExternalError),
}

pub fn execute(vm: &impl VmStarter) -> Result<(), StartVmError> {
    vm.start_vm()
}
