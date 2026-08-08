pub mod create_vm;
pub mod get_vm_status;
pub mod open_vm;
pub mod send_files;
pub mod start_vm;
pub mod stop_vm;
pub mod test_release;
pub mod vm_client;

#[cfg(test)]
pub(super) mod test_support;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmStatus {
    NotCreated,
    Provisioning,
    Stopped,
    Running,
    Unknown,
}
