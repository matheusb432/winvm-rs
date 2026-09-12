use std::process::{Child, Command, Stdio};

use winvm_application::vm::{
    open_vm::{OpenViewerError, Viewer},
    vm_client::ViewerUrl,
};

pub(super) struct SystemViewer;

impl Viewer for SystemViewer {
    fn open(&self, url: &ViewerUrl) -> Result<(), OpenViewerError> {
        eprintln!("opening the Windows VM viewer at {url}");
        let mut command = browser_command(url);
        spawn_browser(&mut command, url)?;
        Ok(())
    }
}

fn spawn_browser(command: &mut Command, url: &ViewerUrl) -> Result<Child, OpenViewerError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| OpenViewerError::Launch {
            url: url.clone(),
            source,
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn spawning_browser_does_not_wait_for_launcher_to_exit() {
        let mut command = Command::new("sleep");
        command.arg("5");

        let mut child = spawn_browser(&mut command, &ViewerUrl::localhost(8006)).unwrap();

        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
