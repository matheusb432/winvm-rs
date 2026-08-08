use super::{ExternalError, VmStatus};

pub trait VmStatusReader {
    fn get_vm_status(&self) -> Result<VmStatus, ExternalError>;
}

pub fn execute(vm: &impl VmStatusReader) -> Result<VmStatus, ExternalError> {
    vm.get_vm_status()
}
