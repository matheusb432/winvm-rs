use std::path::PathBuf;

use thiserror::Error;

use super::vm_client::{VmAcceleration, VmClient, VmClientError, VmContainerState};

pub struct CreateVm;

#[derive(Debug, Error)]
pub enum CreateVmError {
    #[error("KVM acceleration unavailable: {} does not exist", path.display())]
    KvmUnavailable { path: PathBuf },

    #[error("a VM already exists")]
    AlreadyExists,

    #[error(transparent)]
    Client(#[from] VmClientError),
}

#[cqrsy::command]
pub fn execute(_: CreateVm, client: &impl VmClient) -> Result<(), CreateVmError> {
    if let VmAcceleration::Unavailable { path } = client.acceleration() {
        return Err(CreateVmError::KvmUnavailable { path });
    }
    if client.inspect()? != VmContainerState::NotCreated {
        return Err(CreateVmError::AlreadyExists);
    }
    client.provision()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{create_vm, test_support::TestVmClient};

    #[test]
    fn create_provisions_an_absent_vm() {
        let client = TestVmClient::new(VmContainerState::NotCreated);

        create_vm::execute(CreateVm, &client).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Running);
    }

    #[test]
    fn create_rejects_an_existing_vm_before_provisioning() {
        let client = TestVmClient::new(VmContainerState::Stopped);

        let error = create_vm::execute(CreateVm, &client).unwrap_err();

        assert!(matches!(error, CreateVmError::AlreadyExists));
        assert_eq!(client.container_state(), VmContainerState::Stopped);
    }

    #[test]
    fn create_rejects_a_host_without_acceleration() {
        let path = PathBuf::from("missing-kvm");
        let client = TestVmClient::new(VmContainerState::NotCreated)
            .with_acceleration_unavailable(path.clone());

        let error = create_vm::execute(CreateVm, &client).unwrap_err();

        assert!(matches!(
            error,
            CreateVmError::KvmUnavailable { path: error_path } if error_path == path
        ));
        assert_eq!(client.container_state(), VmContainerState::NotCreated);
    }
}
