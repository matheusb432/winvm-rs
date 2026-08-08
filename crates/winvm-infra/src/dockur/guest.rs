use std::fs;

use winvm_application::vm::vm_client::{GuestTestResult, ReleaseArtifact, VmClientError};

use super::{Dockur, JOB_DIRECTORY, filesystem::write_file};

impl Dockur {
    pub(super) fn write_oem_runner(&self) -> Result<(), VmClientError> {
        let install = [
            "@echo off",
            "setlocal EnableExtensions",
            "set RUNNER=%SystemDrive%\\OEM\\winvm-rs-runner.cmd",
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
            "set ROOT=\\\\host.lan\\Data\\winvm-rs",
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

        write_file(
            &self.config.oem_directory().join("install.bat"),
            install.as_bytes(),
        )?;
        write_file(
            &self.config.oem_directory().join("winvm-rs-runner.cmd"),
            runner.as_bytes(),
        )
    }

    pub(super) fn stage_artifact(&self, artifact: &ReleaseArtifact) -> Result<(), VmClientError> {
        let artifact_path = artifact.as_path();
        let file_name = artifact.file_name();
        let root = self.config.shared_directory().join(JOB_DIRECTORY);
        let artifact_directory = root.join("artifact");
        fs::create_dir_all(&artifact_directory).map_err(|source| VmClientError::FileSystem {
            action: "create",
            path: artifact_directory.clone(),
            source,
        })?;
        for stale_name in [
            "exit-code.txt",
            "stdout.txt",
            "stderr.txt",
            "running",
            "job.cmd",
        ] {
            let stale_path = root.join(stale_name);
            if stale_path.exists() {
                fs::remove_file(&stale_path).map_err(|source| VmClientError::FileSystem {
                    action: "remove",
                    path: stale_path,
                    source,
                })?;
            }
        }

        let destination = artifact_directory.join(file_name);
        fs::copy(artifact_path, &destination).map_err(|source| VmClientError::FileSystem {
            action: "copy",
            path: artifact_path.to_path_buf(),
            source,
        })?;

        let job = [
            "@echo off".to_owned(),
            "setlocal EnableExtensions".to_owned(),
            "set ROOT=\\\\host.lan\\Data\\winvm-rs".to_owned(),
            "pushd \"%ROOT%\\artifact\" || exit /b 1".to_owned(),
            format!("\"%ROOT%\\artifact\\{file_name}\""),
            "set EXIT_CODE=%ERRORLEVEL%".to_owned(),
            "popd".to_owned(),
            "exit /b %EXIT_CODE%".to_owned(),
            String::new(),
        ]
        .join("\r\n");
        write_file(&root.join("job.cmd"), job.as_bytes())?;
        Ok(())
    }

    pub(super) fn read_test_result(&self) -> Result<Option<GuestTestResult>, VmClientError> {
        let root = self.config.shared_directory().join(JOB_DIRECTORY);
        let exit_code_path = root.join("exit-code.txt");
        let code = match fs::read_to_string(&exit_code_path) {
            Ok(code) => code,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(VmClientError::FileSystem {
                    action: "read",
                    path: exit_code_path,
                    source,
                });
            }
        };
        let exit_code = code
            .trim()
            .parse::<i32>()
            .map_err(|source| VmClientError::Command {
                message: format!(
                    "invalid guest exit code in {}: {source}",
                    exit_code_path.display()
                ),
            })?;
        let (stdout, stderr) = if exit_code == 0 {
            (String::new(), String::new())
        } else {
            (
                read_optional_output(&root.join("stdout.txt"))?,
                read_optional_output(&root.join("stderr.txt"))?,
            )
        };
        Ok(Some(GuestTestResult::new(exit_code, stdout, stderr)))
    }
}

fn read_optional_output(path: &std::path::Path) -> Result<String, VmClientError> {
    match fs::read_to_string(path) {
        Ok(output) => Ok(output),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(VmClientError::FileSystem {
            action: "read",
            path: path.to_path_buf(),
            source,
        }),
    }
}
