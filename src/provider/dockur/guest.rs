use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use super::{Dockur, JOB_DIR, host_fs::write_file};
use crate::provider::ProviderError;

impl Dockur {
    pub(super) fn write_oem_runner(&self) -> Result<(), ProviderError> {
        let install = [
            "@echo off",
            "setlocal EnableExtensions",
            "set RUNNER=C:\\OEM\\winvm-rs-runner.cmd",
            "schtasks /Create /TN winvm-rs-runner /SC ONLOGON /RL HIGHEST /TR \"\\\"%RUNNER%\\\"\" /F",
            "schtasks /Create /TN winvm-rs-runner-startup /SC ONSTART /RL HIGHEST /TR \"\\\"%RUNNER%\\\"\" /F",
            "start \"\" \"%RUNNER%\"",
            "exit /b 0",
            "",
        ]
        .join("\r\n");
        let runner = [
            "@echo off",
            "setlocal EnableExtensions EnableDelayedExpansion",
            "set ROOT=%USERPROFILE%\\Desktop\\Shared\\winvm-rs",
            "if not exist \"%ROOT%\" mkdir \"%ROOT%\"",
            ":loop",
            "if exist \"%ROOT%\\job.cmd\" (",
            "  echo running>\"%ROOT%\\running\"",
            "  call \"%ROOT%\\job.cmd\" >\"%ROOT%\\stdout.txt\" 2>\"%ROOT%\\stderr.txt\"",
            "  echo !ERRORLEVEL!>\"%ROOT%\\exit-code.txt\"",
            "  del \"%ROOT%\\job.cmd\" >nul 2>nul",
            "  del \"%ROOT%\\running\" >nul 2>nul",
            ")",
            "timeout /t 2 /nobreak >nul",
            "goto loop",
            "",
        ]
        .join("\r\n");

        write_file(&self.config.oem_dir.join("install.bat"), install.as_bytes())?;
        write_file(
            &self.config.oem_dir.join("winvm-rs-runner.cmd"),
            runner.as_bytes(),
        )
    }

    pub(super) fn stage_artifact(&self, artifact: &Path) -> Result<(), ProviderError> {
        if !artifact.is_file() {
            return Err(ProviderError::ArtifactNotFound(artifact.to_path_buf()));
        }
        let file_name = artifact
            .file_name()
            .ok_or_else(|| ProviderError::ArtifactNotFound(artifact.to_path_buf()))?;
        let root = self.config.shared_dir.join(JOB_DIR);
        let artifact_dir = root.join("artifact");
        fs::create_dir_all(&artifact_dir).map_err(|err| {
            ProviderError::Backend(format!(
                "failed to create {}: {err}",
                artifact_dir.display()
            ))
        })?;
        for stale in [
            "exit-code.txt",
            "stdout.txt",
            "stderr.txt",
            "running",
            "job.cmd",
        ] {
            let path = root.join(stale);
            if path.exists() {
                fs::remove_file(&path).map_err(|err| {
                    ProviderError::Backend(format!("failed to remove {}: {err}", path.display()))
                })?;
            }
        }

        let dest = artifact_dir.join(file_name);
        fs::copy(artifact, &dest).map_err(|err| {
            ProviderError::Backend(format!(
                "failed to copy {} to {}: {err}",
                artifact.display(),
                dest.display()
            ))
        })?;

        let file_name = file_name.to_string_lossy();
        let job = [
            "@echo off",
            "setlocal EnableExtensions",
            "set ROOT=%USERPROFILE%\\Desktop\\Shared\\winvm-rs",
            "cd /d \"%ROOT%\\artifact\"",
            &format!("\"%ROOT%\\artifact\\{file_name}\""),
            "exit /b %ERRORLEVEL%",
            "",
        ]
        .join("\r\n");
        write_file(&root.join("job.cmd"), job.as_bytes())
    }

    pub(super) fn wait_for_test_result(&self) -> Result<(), ProviderError> {
        let root = self.config.shared_dir.join(JOB_DIR);
        let exit_code = root.join("exit-code.txt");
        let deadline = Instant::now() + Duration::from_secs(self.config.test_timeout_secs);
        loop {
            if exit_code.exists() {
                let code = fs::read_to_string(&exit_code).map_err(|err| {
                    ProviderError::Backend(format!("failed to read {}: {err}", exit_code.display()))
                })?;
                let code = code.trim().parse::<i32>().map_err(|err| {
                    ProviderError::Backend(format!(
                        "invalid guest exit code in {}: {err}",
                        exit_code.display()
                    ))
                })?;
                if code == 0 {
                    return Ok(());
                }
                let stderr = fs::read_to_string(root.join("stderr.txt")).unwrap_or_default();
                let stdout = fs::read_to_string(root.join("stdout.txt")).unwrap_or_default();
                return Err(ProviderError::GuestFailed(format!(
                    "exit {code}\nstdout:\n{stdout}\nstderr:\n{stderr}"
                )));
            }
            if Instant::now() >= deadline {
                return Err(ProviderError::Timeout(format!(
                    "guest test runner did not write exit-code.txt within {} seconds",
                    self.config.test_timeout_secs
                )));
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}
