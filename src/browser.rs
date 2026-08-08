use std::process::{Command, Stdio};

use winvm_application::vm::{
    open_vm::{OpenViewerError, Viewer},
    vm_client::ViewerUrl,
};

pub(super) struct SystemViewer;

impl Viewer for SystemViewer {
    fn open(&self, url: &ViewerUrl) -> Result<(), OpenViewerError> {
        eprintln!("opening the Windows VM viewer at {url}");
        let status = browser_command(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|source| OpenViewerError::Launch {
                url: url.clone(),
                source,
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(OpenViewerError::Failed { status })
        }
    }
}

#[cfg(target_os = "windows")]
fn browser_command(url: &ViewerUrl) -> Command {
    let mut command = Command::new("cmd");
    command.args(["/C", "start", "", url.as_str()]);
    command
}

#[cfg(target_os = "macos")]
fn browser_command(url: &ViewerUrl) -> Command {
    let mut command = Command::new("open");
    command.arg(url.as_str());
    command
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn browser_command(url: &ViewerUrl) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(url.as_str());
    command
}
