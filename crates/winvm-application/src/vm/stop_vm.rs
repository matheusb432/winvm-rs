use thiserror::Error;

use super::ExternalError;

pub trait VmStopper {
    fn stop_vm(&self) -> Result<(), StopVmError>;
}

#[derive(Debug, Error)]
pub enum StopVmError {
    #[error("no VM exists yet; run `winvm-rs create` first")]
    NotCreated,

    #[error(transparent)]
    External(#[from] ExternalError),
}

pub fn execute(vm: &impl VmStopper) -> Result<(), StopVmError> {
    vm.stop_vm()
}
