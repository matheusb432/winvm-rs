use std::path::PathBuf;

use thiserror::Error;

use super::vm_client::{VmAcceleration, VmClient, VmClientError, VmContainerState};

pub struct StartVm;

#[derive(Debug, Error)]
pub enum StartVmError {
    #[error("KVM acceleration unavailable: {} does not exist", path.display())]
    KvmUnavailable { path: PathBuf },

    #[error("no VM exists yet; run `winvm-rs create` first")]
    NotCreated,

    #[error(transparent)]
    Client(#[from] VmClientError),
}

#[cqrsy::command]
pub fn execute(_: StartVm, client: &impl VmClient) -> Result<(), StartVmError> {
    if let VmAcceleration::Unavailable { path } = client.acceleration() {
        return Err(StartVmError::KvmUnavailable { path });
    }
    match client.inspect()? {
        VmContainerState::NotCreated => return Err(StartVmError::NotCreated),
        VmContainerState::Running => {}
        VmContainerState::Stopped | VmContainerState::Unknown => client.start()?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{start_vm, test_support::TestVmClient};

    #[test]
    fn start_transitions_non_running_container_states_to_running() {
        for container_state in [VmContainerState::Stopped, VmContainerState::Unknown] {
            let client = TestVmClient::new(container_state);

            start_vm::execute(StartVm, &client).unwrap();

            assert_eq!(client.container_state(), VmContainerState::Running);
        }
    }

    #[test]
    fn start_rejects_an_absent_vm() {
        let client = TestVmClient::new(VmContainerState::NotCreated);

        let error = start_vm::execute(StartVm, &client).unwrap_err();

        assert!(matches!(error, StartVmError::NotCreated));
        assert_eq!(client.container_state(), VmContainerState::NotCreated);
    }
}
