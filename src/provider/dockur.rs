//! dockur/windows adapter (ADR-0001) — drives `docker run/start/stop/inspect`.
//!
//! [`VmConfig`] maps onto dockur env vars: `VERSION`=version, `RAM_SIZE`=ram, `CPU_CORES`=cpus,
//! `DISK_SIZE`=disk, container name=name. `/oem/install.bat` installs the guest runner, and
//! `/shared` carries staged artifacts plus stdout/stderr/exit-code results.

use std::{
    fs, io,
    net::{SocketAddr, TcpStream},
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use super::{Provider, ProviderError, VmConfig, VmStatus};

const IMAGE: &str = "docker.io/dockurr/windows";
const STOP_TIMEOUT_SECS: &str = "120";
const JOB_DIR: &str = "winvm-rs";

/// The dockur/windows backend.
pub struct Dockur {
    config: VmConfig,
    docker: Box<dyn DockerRunner>,
}

impl Dockur {
    /// Builds the adapter for a resolved [`VmConfig`].
    #[must_use]
    pub fn new(config: VmConfig) -> Self {
        Self::with_runner(config, SystemDocker)
    }

    fn with_runner(config: VmConfig, docker: impl DockerRunner + 'static) -> Self {
        Self {
            config,
            docker: Box::new(docker),
        }
    }
}

trait DockerRunner {
    fn run(&self, args: &[String]) -> io::Result<CommandOutput>;
}

struct SystemDocker;

impl DockerRunner for SystemDocker {
    fn run(&self, args: &[String]) -> io::Result<CommandOutput> {
        let output = Command::new("docker").args(args).output()?;
        Ok(CommandOutput {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[derive(Debug, Clone)]
struct CommandOutput {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CommandOutput {
    fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerInspect {
    state: DockerState,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DockerState {
    status: String,
    running: bool,
}

impl Dockur {
    fn docker(&self, args: Vec<String>) -> Result<CommandOutput, ProviderError> {
        let output = self.docker_raw(&args)?;
        if output.success() {
            Ok(output)
        } else {
            Err(ProviderError::Backend(command_failure(&args, &output)))
        }
    }

    fn docker_raw(&self, args: &[String]) -> Result<CommandOutput, ProviderError> {
        self.docker.run(args).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                ProviderError::BackendUnavailable("docker".to_owned())
            } else {
                ProviderError::Backend(format!("failed to run docker: {err}"))
            }
        })
    }

    fn container_state(&self) -> Result<Option<DockerState>, ProviderError> {
        let args = vec![
            "inspect".to_owned(),
            "--type".to_owned(),
            "container".to_owned(),
            self.config.name.clone(),
        ];
        let output = self.docker_raw(&args)?;
        if !output.success() {
            if is_missing_container(&output) {
                return Ok(None);
            }
            return Err(ProviderError::Backend(command_failure(&args, &output)));
        }

        let mut inspect: Vec<DockerInspect> =
            serde_json::from_str(&output.stdout).map_err(|err| {
                ProviderError::Backend(format!("failed to parse docker inspect output: {err}"))
            })?;
        Ok(inspect.pop().map(|container| container.state))
    }

    fn ensure_kvm(&self) -> Result<(), ProviderError> {
        if self.config.kvm_path.exists() {
            Ok(())
        } else {
            Err(ProviderError::KvmUnavailable(format!(
                "{} does not exist",
                self.config.kvm_path.display()
            )))
        }
    }

    fn prepare_host_dirs(&self) -> Result<(), ProviderError> {
        for path in [
            &self.config.storage_dir,
            &self.config.shared_dir,
            &self.config.oem_dir,
        ] {
            fs::create_dir_all(path).map_err(|err| {
                ProviderError::Backend(format!("failed to create {}: {err}", path.display()))
            })?;
        }
        self.write_oem_runner()
    }

    fn write_oem_runner(&self) -> Result<(), ProviderError> {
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

    fn create_args(&self) -> Vec<String> {
        vec![
            "run".to_owned(),
            "--detach".to_owned(),
            "--name".to_owned(),
            self.config.name.clone(),
            "--device".to_owned(),
            self.config.kvm_path.display().to_string(),
            "--device".to_owned(),
            "/dev/net/tun".to_owned(),
            "--cap-add".to_owned(),
            "NET_ADMIN".to_owned(),
            "-p".to_owned(),
            format!("{}:8006", self.config.web_port),
            "-p".to_owned(),
            format!("{}:3389/tcp", self.config.rdp_port),
            "-p".to_owned(),
            format!("{}:3389/udp", self.config.rdp_port),
            "-e".to_owned(),
            format!("VERSION={}", self.config.version.as_dockur()),
            "-e".to_owned(),
            format!("RAM_SIZE={}", self.config.ram),
            "-e".to_owned(),
            format!("CPU_CORES={}", self.config.cpus),
            "-e".to_owned(),
            format!("DISK_SIZE={}", self.config.disk),
            "-v".to_owned(),
            format!("{}:/storage", self.config.storage_dir.display()),
            "-v".to_owned(),
            format!("{}:/shared", self.config.shared_dir.display()),
            "-v".to_owned(),
            format!("{}:/oem", self.config.oem_dir.display()),
            "--stop-timeout".to_owned(),
            STOP_TIMEOUT_SECS.to_owned(),
            IMAGE.to_owned(),
        ]
    }

    fn guest_ready(&self) -> bool {
        if self.config.rdp_port == 0 {
            return false;
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], self.config.rdp_port));
        TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
    }

    fn stop_if_running(&self) -> Result<(), ProviderError> {
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if state.running {
            self.docker(vec![
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECS.to_owned(),
                self.config.name.clone(),
            ])?;
        }
        Ok(())
    }

    fn ensure_golden(&self) -> Result<(), ProviderError> {
        if self.config.golden_dir.exists() {
            return Ok(());
        }
        if !self.config.storage_dir.exists() {
            return Err(ProviderError::Backend(format!(
                "storage directory {} does not exist; run `winvm-rs create` and finish Windows setup first",
                self.config.storage_dir.display()
            )));
        }
        copy_dir(&self.config.storage_dir, &self.config.golden_dir)
    }

    fn reset_storage_from_golden(&self) -> Result<(), ProviderError> {
        if self.config.storage_dir.exists() {
            fs::remove_dir_all(&self.config.storage_dir).map_err(|err| {
                ProviderError::Backend(format!(
                    "failed to remove {}: {err}",
                    self.config.storage_dir.display()
                ))
            })?;
        }
        copy_dir(&self.config.golden_dir, &self.config.storage_dir)
    }

    fn wait_until_ready(&self) -> Result<(), ProviderError> {
        let timeout = Duration::from_secs(self.config.readiness_timeout_secs);
        let deadline = Instant::now() + timeout;
        loop {
            if self.status()? == VmStatus::Running {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(ProviderError::Timeout(format!(
                    "Windows guest did not become RDP-ready within {} seconds",
                    self.config.readiness_timeout_secs
                )));
            }
            thread::sleep(Duration::from_secs(2));
        }
    }

    fn stage_artifact(&self, artifact: &Path) -> Result<(), ProviderError> {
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

    fn wait_for_test_result(&self) -> Result<(), ProviderError> {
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

impl Provider for Dockur {
    fn create(&self) -> Result<(), ProviderError> {
        self.ensure_kvm()?;
        if self.container_state()?.is_some() {
            return Err(ProviderError::AlreadyExists);
        }
        self.prepare_host_dirs()?;
        self.docker(self.create_args())?;
        Ok(())
    }

    fn up(&self) -> Result<(), ProviderError> {
        self.ensure_kvm()?;
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if !state.running {
            self.docker(vec!["start".to_owned(), self.config.name.clone()])?;
        }
        Ok(())
    }

    fn down(&self) -> Result<(), ProviderError> {
        let Some(state) = self.container_state()? else {
            return Err(ProviderError::NotCreated);
        };
        if state.running {
            self.docker(vec![
                "stop".to_owned(),
                "--time".to_owned(),
                STOP_TIMEOUT_SECS.to_owned(),
                self.config.name.clone(),
            ])?;
        }
        Ok(())
    }

    fn status(&self) -> Result<VmStatus, ProviderError> {
        let Some(state) = self.container_state()? else {
            return Ok(VmStatus::NotCreated);
        };
        if state.running {
            if self.guest_ready() {
                Ok(VmStatus::Running)
            } else {
                Ok(VmStatus::Provisioning)
            }
        } else {
            match state.status.as_str() {
                "created" | "exited" => Ok(VmStatus::Stopped),
                _ => Ok(VmStatus::Unknown),
            }
        }
    }

    fn test(&self, artifact: &Path) -> Result<(), ProviderError> {
        if !artifact.is_file() {
            return Err(ProviderError::ArtifactNotFound(artifact.to_path_buf()));
        }
        self.ensure_kvm()?;
        if self.container_state()?.is_none() {
            return Err(ProviderError::NotCreated);
        }
        self.stop_if_running()?;
        self.ensure_golden()?;
        self.reset_storage_from_golden()?;
        self.up()?;
        self.wait_until_ready()?;
        self.stage_artifact(artifact)?;
        self.wait_for_test_result()
    }

    fn viewer_url(&self) -> Option<String> {
        Some(format!("http://localhost:{}", self.config.web_port))
    }
}

fn is_missing_container(output: &CommandOutput) -> bool {
    output.stderr.contains("No such object")
        || output.stderr.contains("No such container")
        || output.stdout.contains("No such object")
        || output.stdout.contains("No such container")
}

fn command_failure(args: &[String], output: &CommandOutput) -> String {
    let detail = if output.stderr.trim().is_empty() {
        output.stdout.trim()
    } else {
        output.stderr.trim()
    };
    format!(
        "docker {} exited {:?}: {detail}",
        args.join(" "),
        output.code
    )
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ProviderError> {
    fs::write(path, bytes)
        .map_err(|err| ProviderError::Backend(format!("failed to write {}: {err}", path.display())))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), ProviderError> {
    if !from.is_dir() {
        return Err(ProviderError::Backend(format!(
            "{} is not a directory",
            from.display()
        )));
    }
    fs::create_dir_all(to).map_err(|err| {
        ProviderError::Backend(format!("failed to create {}: {err}", to.display()))
    })?;
    for entry in fs::read_dir(from).map_err(|err| {
        ProviderError::Backend(format!("failed to read {}: {err}", from.display()))
    })? {
        let entry = entry.map_err(|err| {
            ProviderError::Backend(format!("failed to read {} entry: {err}", from.display()))
        })?;
        let source = entry.path();
        let dest = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir(&source, &dest)?;
        } else {
            fs::copy(&source, &dest).map_err(|err| {
                ProviderError::Backend(format!(
                    "failed to copy {} to {}: {err}",
                    source.display(),
                    dest.display()
                ))
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        collections::VecDeque,
        fs, io,
        net::TcpListener,
        path::PathBuf,
        rc::Rc,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::*;
    use crate::provider::WinVersion;

    #[derive(Clone, Default)]
    struct ScriptedDocker {
        state: Rc<RefCell<ScriptedState>>,
    }

    #[derive(Default)]
    struct ScriptedState {
        calls: Vec<Vec<String>>,
        outputs: VecDeque<io::Result<CommandOutput>>,
    }

    impl ScriptedDocker {
        fn push(&self, output: io::Result<CommandOutput>) {
            self.state.borrow_mut().outputs.push_back(output);
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.state.borrow().calls.clone()
        }
    }

    impl DockerRunner for ScriptedDocker {
        fn run(&self, args: &[String]) -> io::Result<CommandOutput> {
            let mut state = self.state.borrow_mut();
            state.calls.push(args.to_vec());
            state.outputs.pop_front().unwrap()
        }
    }

    fn output(code: i32, stdout: &str, stderr: &str) -> CommandOutput {
        CommandOutput {
            code: Some(code),
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    fn temp_root() -> PathBuf {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("winvm-rs-test-{now}"))
    }

    fn config(root: PathBuf) -> VmConfig {
        let kvm = root.join("kvm");
        fs::create_dir_all(&root).unwrap();
        fs::write(&kvm, "").unwrap();
        VmConfig {
            version: WinVersion::Ltsc,
            ram: "8G".to_owned(),
            cpus: 4,
            disk: "96G".to_owned(),
            name: "wvm-test".to_owned(),
            storage_dir: root.join("storage"),
            shared_dir: root.join("shared"),
            oem_dir: root.join("oem"),
            golden_dir: root.join("golden"),
            kvm_path: kvm,
            web_port: 18006,
            rdp_port: 0,
            readiness_timeout_secs: 1,
            test_timeout_secs: 1,
        }
    }

    #[test]
    fn create_runs_dockur_with_configured_env_and_mounts() {
        let root = temp_root();
        let cfg = config(root.clone());
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(1, "", "No such object: wvm-test")));
        docker.push(Ok(output(0, "container-id\n", "")));

        Dockur::with_runner(cfg, docker.clone()).create().unwrap();

        let calls = docker.calls();
        assert_eq!(calls[0], ["inspect", "--type", "container", "wvm-test"]);
        assert_eq!(calls[1][0], "run");
        assert!(calls[1].contains(&"--detach".to_owned()));
        assert!(calls[1].contains(&"--name".to_owned()));
        assert!(calls[1].contains(&"wvm-test".to_owned()));
        assert!(calls[1].contains(&"-e".to_owned()));
        assert!(calls[1].contains(&"VERSION=11l".to_owned()));
        assert!(calls[1].contains(&"RAM_SIZE=8G".to_owned()));
        assert!(calls[1].contains(&"CPU_CORES=4".to_owned()));
        assert!(calls[1].contains(&"DISK_SIZE=96G".to_owned()));
        assert!(calls[1].contains(&format!("{}:/storage", root.join("storage").display())));
        assert!(calls[1].contains(&format!("{}:/shared", root.join("shared").display())));
        assert!(calls[1].contains(&format!("{}:/oem", root.join("oem").display())));
        assert!(root.join("oem/install.bat").exists());
        assert!(root.join("oem/winvm-rs-runner.cmd").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn status_reports_not_created_when_container_is_absent() {
        let root = temp_root();
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(1, "", "No such object: wvm-test")));

        let status = Dockur::with_runner(config(root.clone()), docker)
            .status()
            .unwrap();

        assert_eq!(status, VmStatus::NotCreated);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn status_reports_running_when_container_runs_and_rdp_is_ready() {
        let root = temp_root();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut cfg = config(root.clone());
        cfg.rdp_port = port;
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));

        let status = Dockur::with_runner(cfg, docker).status().unwrap();

        assert_eq!(status, VmStatus::Running);
        drop(listener);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn up_starts_an_existing_container() {
        let root = temp_root();
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"exited","Running":false}}]"#,
            "",
        )));
        docker.push(Ok(output(0, "wvm-test\n", "")));

        Dockur::with_runner(config(root.clone()), docker.clone())
            .up()
            .unwrap();

        assert_eq!(docker.calls()[1], ["start", "wvm-test"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn down_stops_an_existing_container_with_dockur_timeout() {
        let root = temp_root();
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));
        docker.push(Ok(output(0, "wvm-test\n", "")));

        Dockur::with_runner(config(root.clone()), docker.clone())
            .down()
            .unwrap();

        assert_eq!(docker.calls()[1], ["stop", "--time", "120", "wvm-test"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn test_resets_from_golden_stages_artifact_and_waits_for_guest_success() {
        let root = temp_root();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut cfg = config(root.clone());
        cfg.rdp_port = port;
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));
        docker.push(Ok(output(0, "wvm-test\n", "")));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"exited","Running":false}}]"#,
            "",
        )));
        docker.push(Ok(output(0, "wvm-test\n", "")));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));

        fs::create_dir_all(&cfg.storage_dir).unwrap();
        fs::write(cfg.storage_dir.join("dirty.txt"), "dirty").unwrap();
        fs::create_dir_all(&cfg.golden_dir).unwrap();
        fs::write(cfg.golden_dir.join("clean.txt"), "clean").unwrap();
        let artifact = root.join("app.exe");
        fs::write(&artifact, "binary").unwrap();
        let result_root = cfg.shared_dir.join(JOB_DIR);
        let watcher = thread::spawn({
            let result_root = result_root.clone();
            move || {
                for _ in 0..100 {
                    if result_root.join("job.cmd").exists() {
                        fs::write(result_root.join("exit-code.txt"), "0").unwrap();
                        return;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                panic!("job.cmd was not staged");
            }
        });

        Dockur::with_runner(cfg, docker.clone())
            .test(&artifact)
            .unwrap();
        watcher.join().unwrap();

        assert!(!root.join("storage/dirty.txt").exists());
        assert_eq!(
            fs::read_to_string(root.join("storage/clean.txt")).unwrap(),
            "clean"
        );
        assert_eq!(
            fs::read_to_string(result_root.join("artifact/app.exe")).unwrap(),
            "binary"
        );
        assert!(
            fs::read_to_string(result_root.join("job.cmd"))
                .unwrap()
                .contains("app.exe")
        );
        assert_eq!(docker.calls()[2], ["stop", "--time", "120", "wvm-test"]);
        assert_eq!(docker.calls()[4], ["start", "wvm-test"]);
        drop(listener);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn test_surfaces_guest_failure_with_captured_output() {
        let root = temp_root();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut cfg = config(root.clone());
        cfg.rdp_port = port;
        let docker = ScriptedDocker::default();
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"exited","Running":false}}]"#,
            "",
        )));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"exited","Running":false}}]"#,
            "",
        )));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"exited","Running":false}}]"#,
            "",
        )));
        docker.push(Ok(output(0, "wvm-test\n", "")));
        docker.push(Ok(output(
            0,
            r#"[{"State":{"Status":"running","Running":true}}]"#,
            "",
        )));

        fs::create_dir_all(&cfg.golden_dir).unwrap();
        fs::write(cfg.golden_dir.join("clean.txt"), "clean").unwrap();
        let artifact = root.join("app.exe");
        fs::write(&artifact, "binary").unwrap();
        let result_root = cfg.shared_dir.join(JOB_DIR);
        let watcher = thread::spawn({
            let result_root = result_root.clone();
            move || {
                for _ in 0..100 {
                    if result_root.join("job.cmd").exists() {
                        fs::write(result_root.join("stdout.txt"), "out").unwrap();
                        fs::write(result_root.join("stderr.txt"), "boom").unwrap();
                        fs::write(result_root.join("exit-code.txt"), "7").unwrap();
                        return;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                panic!("job.cmd was not staged");
            }
        });

        let err = Dockur::with_runner(cfg, docker)
            .test(&artifact)
            .unwrap_err();
        watcher.join().unwrap();

        assert!(err.to_string().contains("exit 7"));
        assert!(err.to_string().contains("boom"));
        drop(listener);
        fs::remove_dir_all(root).unwrap();
    }
}
