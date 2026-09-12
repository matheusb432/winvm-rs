use thiserror::Error;

use super::vm_client::{VmClient, VmClientError, VmContainerState};

pub struct StopVm;

#[derive(Debug, Error)]
pub enum StopVmError {
    #[error("no VM exists yet; run `winvm-rs create` first")]
    NotCreated,

    #[error(transparent)]
    Client(#[from] VmClientError),
}

#[cqrsy::command]
pub fn execute(_: StopVm, client: &impl VmClient) -> Result<(), StopVmError> {
    match client.inspect()? {
        VmContainerState::NotCreated => return Err(StopVmError::NotCreated),
        VmContainerState::Running => client.stop()?,
        VmContainerState::Stopped | VmContainerState::Unknown => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{stop_vm, test_support::TestVmClient};

    #[test]
    fn stop_transitions_a_running_vm_to_stopped() {
        let client = TestVmClient::new(VmContainerState::Running);

        stop_vm::execute(StopVm, &client).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Stopped);
    }

    #[test]
    fn stop_preserves_non_running_container_states() {
        for container_state in [VmContainerState::Stopped, VmContainerState::Unknown] {
            let client = TestVmClient::new(container_state);

            stop_vm::execute(StopVm, &client).unwrap();

            assert_eq!(client.container_state(), container_state);
        }
    }
}
