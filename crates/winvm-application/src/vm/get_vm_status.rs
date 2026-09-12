use super::{
    VmStatus,
    vm_client::{VmClient, VmClientError, VmContainerState},
};

pub struct GetVmStatus;

#[cqrsy::query]
pub fn execute(_: GetVmStatus, client: &impl VmClient) -> Result<VmStatus, VmClientError> {
    let status = match client.inspect()? {
        VmContainerState::NotCreated => VmStatus::NotCreated,
        VmContainerState::Running if client.guest_is_ready() => VmStatus::Running,
        VmContainerState::Running => VmStatus::Provisioning,
        VmContainerState::Stopped => VmStatus::Stopped,
        VmContainerState::Unknown => VmStatus::Unknown,
    };
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{get_vm_status, test_support::TestVmClient};

    #[test]
    fn running_container_is_provisioning_until_the_guest_is_ready() {
        let provisioning = TestVmClient::new(VmContainerState::Running);
        let ready = TestVmClient::new(VmContainerState::Running).with_guest_ready();

        assert_eq!(
            get_vm_status::execute(GetVmStatus, &provisioning).unwrap(),
            VmStatus::Provisioning
        );
        assert_eq!(
            get_vm_status::execute(GetVmStatus, &ready).unwrap(),
            VmStatus::Running
        );
    }

    #[test]
    fn container_state_maps_to_caller_status() {
        for (container_state, expected_status) in [
            (VmContainerState::NotCreated, VmStatus::NotCreated),
            (VmContainerState::Stopped, VmStatus::Stopped),
            (VmContainerState::Unknown, VmStatus::Unknown),
        ] {
            let client = TestVmClient::new(container_state);
            assert_eq!(
                get_vm_status::execute(GetVmStatus, &client).unwrap(),
                expected_status
            );
        }
    }
}
