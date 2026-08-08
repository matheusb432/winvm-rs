use std::path::PathBuf;

use thiserror::Error;

use super::ExternalError;

pub trait VmCreator {
    fn create_vm(&self) -> Result<(), CreateVmError>;
}

#[derive(Debug, Error)]
pub enum CreateVmError {
    #[error("KVM acceleration unavailable: {} does not exist", path.display())]
    KvmUnavailable { path: PathBuf },

    #[error("a VM already exists")]
    AlreadyExists,

    #[error(transparent)]
    External(#[from] ExternalError),
}

pub fn execute(vm: &impl VmCreator) -> Result<(), CreateVmError> {
    vm.create_vm()
}
