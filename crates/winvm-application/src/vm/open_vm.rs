use std::{fmt, io};

use thiserror::Error;

use super::{
    ExternalError, VmStatus,
    create_vm::{self, CreateVmError, VmCreator},
    get_vm_status::{self, VmStatusReader},
    start_vm::{self, StartVmError, VmStarter},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerUrl(String);

impl ViewerUrl {
    #[must_use]
    pub fn localhost(port: u16) -> Self {
        Self(format!("http://localhost:{port}"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ViewerUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub trait VmViewer {
    fn viewer_url(&self) -> ViewerUrl;
}

pub trait Viewer {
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
    Status(ExternalError),

    #[error(transparent)]
    Create(#[from] CreateVmError),

    #[error(transparent)]
    Start(#[from] StartVmError),

    #[error(transparent)]
    Viewer(#[from] OpenViewerError),
}

pub fn execute(
    vm: &(impl VmStatusReader + VmCreator + VmStarter + VmViewer),
    viewer: &impl Viewer,
) -> Result<(), OpenVmError> {
    match get_vm_status::execute(vm).map_err(OpenVmError::Status)? {
        VmStatus::NotCreated => create_vm::execute(vm)?,
        VmStatus::Stopped => start_vm::execute(vm)?,
        VmStatus::Provisioning | VmStatus::Running | VmStatus::Unknown => {}
    }

    viewer.open(&vm.viewer_url())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    struct InMemoryVm {
        status: Cell<VmStatus>,
    }

    impl InMemoryVm {
        fn with_status(status: VmStatus) -> Self {
            Self {
                status: Cell::new(status),
            }
        }
    }

    impl VmStatusReader for InMemoryVm {
        fn get_vm_status(&self) -> Result<VmStatus, ExternalError> {
            Ok(self.status.get())
        }
    }

    impl VmCreator for InMemoryVm {
        fn create_vm(&self) -> Result<(), CreateVmError> {
            self.status.set(VmStatus::Provisioning);
            Ok(())
        }
    }

    impl VmStarter for InMemoryVm {
        fn start_vm(&self) -> Result<(), StartVmError> {
            self.status.set(VmStatus::Running);
            Ok(())
        }
    }

    impl VmViewer for InMemoryVm {
        fn viewer_url(&self) -> ViewerUrl {
            ViewerUrl::localhost(8006)
        }
    }

    #[derive(Default)]
    struct RecordingViewer {
        opened: RefCell<Vec<ViewerUrl>>,
    }

    impl Viewer for RecordingViewer {
        fn open(&self, url: &ViewerUrl) -> Result<(), OpenViewerError> {
            self.opened.borrow_mut().push(url.clone());
            Ok(())
        }
    }

    #[test]
    fn open_provisions_an_absent_vm_before_opening_its_viewer() {
        let vm = InMemoryVm::with_status(VmStatus::NotCreated);
        let viewer = RecordingViewer::default();

        execute(&vm, &viewer).unwrap();

        assert_eq!(vm.status.get(), VmStatus::Provisioning);
        assert_eq!(*viewer.opened.borrow(), [ViewerUrl::localhost(8006)]);
    }

    #[test]
    fn open_starts_a_stopped_vm_before_opening_its_viewer() {
        let vm = InMemoryVm::with_status(VmStatus::Stopped);
        let viewer = RecordingViewer::default();

        execute(&vm, &viewer).unwrap();

        assert_eq!(vm.status.get(), VmStatus::Running);
        assert_eq!(*viewer.opened.borrow(), [ViewerUrl::localhost(8006)]);
    }

    #[test]
    fn open_preserves_a_running_vm_and_opens_its_viewer() {
        let vm = InMemoryVm::with_status(VmStatus::Running);
        let viewer = RecordingViewer::default();

        execute(&vm, &viewer).unwrap();

        assert_eq!(vm.status.get(), VmStatus::Running);
        assert_eq!(*viewer.opened.borrow(), [ViewerUrl::localhost(8006)]);
    }
}
