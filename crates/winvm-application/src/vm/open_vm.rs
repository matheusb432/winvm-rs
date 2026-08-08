use std::io;

use thiserror::Error;

use super::{
    VmStatus,
    create_vm::{self, CreateVm, CreateVmError},
    get_vm_status::{self, GetVmStatus},
    start_vm::{self, StartVm, StartVmError},
    vm_client::{ViewerUrl, VmClient, VmClientError},
};

pub struct OpenVm;

pub trait Viewer: Send + Sync + 'static {
    fn open(&self, url: &ViewerUrl) -> Result<(), OpenViewerError>;
}

#[derive(Debug, Error)]
pub enum OpenViewerError {
    #[error("failed to launch a browser for {url}: {source}")]
    Launch {
        url: ViewerUrl,
        #[source]
        source: io::Error,
    },

    #[error("browser launcher exited with status {status}")]
    Failed { status: std::process::ExitStatus },
}

#[derive(Debug, Error)]
pub enum OpenVmError {
    #[error(transparent)]
    Status(#[from] VmClientError),

    #[error(transparent)]
    Create(#[from] CreateVmError),

    #[error(transparent)]
    Start(#[from] StartVmError),

    #[error(transparent)]
    Viewer(#[from] OpenViewerError),
}

#[cqrsy::command]
pub fn execute(_: OpenVm, client: &impl VmClient, viewer: &impl Viewer) -> Result<(), OpenVmError> {
    match get_vm_status::execute(GetVmStatus, client)? {
        VmStatus::NotCreated => create_vm::execute(CreateVm, client)?,
        VmStatus::Stopped => start_vm::execute(StartVm, client)?,
        VmStatus::Provisioning | VmStatus::Running | VmStatus::Unknown => {}
    }

    viewer.open(&client.viewer_url())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::*;
    use crate::vm::{test_support::TestVmClient, vm_client::VmContainerState};

    #[derive(Default)]
    struct RecordingViewer {
        opened: Mutex<Vec<ViewerUrl>>,
    }

    impl RecordingViewer {
        fn opened(&self) -> MutexGuard<'_, Vec<ViewerUrl>> {
            self.opened
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    impl Viewer for RecordingViewer {
        fn open(&self, url: &ViewerUrl) -> Result<(), OpenViewerError> {
            self.opened().push(url.clone());
            Ok(())
        }
    }

    #[test]
    fn open_provisions_an_absent_vm_before_opening_its_viewer() {
        let client = TestVmClient::new(VmContainerState::NotCreated);
        let viewer = RecordingViewer::default();

        execute(OpenVm, &client, &viewer).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Running);
        assert_eq!(*viewer.opened(), [ViewerUrl::localhost(8006)]);
    }

    #[test]
    fn open_starts_a_stopped_vm_before_opening_its_viewer() {
        let client = TestVmClient::new(VmContainerState::Stopped);
        let viewer = RecordingViewer::default();

        execute(OpenVm, &client, &viewer).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Running);
        assert_eq!(*viewer.opened(), [ViewerUrl::localhost(8006)]);
    }

    #[test]
    fn open_preserves_a_running_vm_and_opens_its_viewer() {
        let client = TestVmClient::new(VmContainerState::Running).with_guest_ready();
        let viewer = RecordingViewer::default();

        execute(OpenVm, &client, &viewer).unwrap();

        assert_eq!(client.container_state(), VmContainerState::Running);
        assert_eq!(*viewer.opened(), [ViewerUrl::localhost(8006)]);
    }
}
