use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
    thread,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, ensure};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Vm {
    home: PathBuf,
}

impl Vm {
    fn call(&self, arguments: &[&str]) -> Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_winvm-rs"))
            .arg("--home")
            .arg(&self.home)
            .arg("--json")
            .args(arguments)
            .output()
            .context("run the real VM CLI")
    }

    fn success(&self, arguments: &[&str]) -> Result<Value> {
        let output = self.call(arguments)?;
        ensure!(
            output.status.success(),
            "CLI failed: {}\n{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    fn probe(&self, cwd: &str, arguments: &[&str]) -> Result<Value> {
        let mut command = vec!["exec", "--cwd", cwd, "--", ".\\probe.exe"];
        command.extend_from_slice(arguments);
        self.success(&command)
    }
}

/// Requires a prepared, disposable selected state. Leaves the VM running.
#[test]
#[ignore = "set WINVM_RS_LIVE_HOME and run just test-vm explicitly"]
fn windows_guest_toolbox() -> Result<()> {
    let vm = Vm {
        home: env::var_os("WINVM_RS_LIVE_HOME")
            .map(PathBuf::from)
            .context("WINVM_RS_LIVE_HOME must select a disposable prepared VM home")?,
    };
    let files = tempfile::tempdir()?;
    let suffix = files
        .path()
        .file_name()
        .context("temporary directory has no name")?
        .to_string_lossy();
    let guest = format!(r"%USERPROFILE%\winvm-smoke-{suffix}");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Probe.cs");
    vm.success(&[
        "send",
        source.to_str().context("fixture path is not UTF-8")?,
        &format!("{guest}\\Probe.cs"),
    ])?;
    vm.success(&[
        "exec",
        "--cwd",
        &guest,
        "--",
        r"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe",
        "/nologo",
        "/r:System.Web.Extensions.dll",
        "/r:System.Windows.Forms.dll",
        "/out:probe.exe",
        "Probe.cs",
    ])?;

    check_commands(&vm, &guest)?;
    check_transfers(&vm, &guest, files.path())?;
    check_authentication(&vm)?;
    check_processes(&vm, &guest)?;
    check_desktop(&vm, &guest, files.path())?;
    Ok(())
}

fn check_commands(vm: &Vm, guest: &str) -> Result<()> {
    let identity = vm.success(&["exec", "--", "whoami.exe", "/groups"])?;
    ensure!(
        identity["job"]["elevated"] == false,
        "ordinary commands must use the standard user"
    );
    ensure!(
        !identity["logs"]["stdout"]
            .as_str()
            .unwrap_or_default()
            .contains("S-1-5-32-544"),
        "standard account belongs to Administrators"
    );
    let elevated = vm.success(&["exec", "--elevated", "--", "whoami.exe"])?;
    ensure!(
        elevated["job"]["elevated"] == true
            && elevated["logs"]["stdout"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .contains("system"),
        "elevated execution must identify SYSTEM"
    );

    let arguments = [
        "a b",
        "quote\"inside",
        r"trailing\",
        "",
        "a&b",
        "%PATH%",
        "日本語",
    ];
    let mut probe = vec!["args"];
    probe.extend_from_slice(&arguments);
    let result = vm.probe(guest, &probe)?;
    let actual: Vec<String> = serde_json::from_str(
        result["logs"]["stdout"]
            .as_str()
            .context("missing stdout")?,
    )?;
    ensure!(
        actual == arguments,
        "Windows argument quoting changed values: {actual:?}"
    );

    let failure = vm.call(&["exec", "--cwd", guest, "--", ".\\probe.exe", "exit"])?;
    ensure!(
        failure.status.code() == Some(1),
        "guest failures must map to host exit 1"
    );
    let failure: Value = serde_json::from_slice(&failure.stdout)?;
    ensure!(
        failure["job"]["exit_code"] == 7 && failure["logs"]["stderr"] == "stderr marker\r\n",
        "guest failure details were lost"
    );

    Ok(())
}

fn check_transfers(vm: &Vm, guest: &str, files: &std::path::Path) -> Result<()> {
    let payload = files.join("payload.bin");
    fs::write(&payload, [0, 1, 0xff, 0x80, 0x0a])?;
    vm.success(&[
        "send",
        payload.to_str().context("payload path is not UTF-8")?,
        &format!("{guest}\\payload.bin"),
    ])?;
    let returned = files.join("returned.bin");
    vm.success(&[
        "get",
        &format!("{guest}\\payload.bin"),
        returned.to_str().context("download path is not UTF-8")?,
    ])?;
    ensure!(
        fs::read(payload)? == fs::read(returned)?,
        "binary transfer changed bytes"
    );

    let script = files.join("check.cmd");
    let profile = vm.success(&["exec", "--", "cmd.exe", "/c", "echo", "%USERPROFILE%"])?;
    let program = guest.replace(
        "%USERPROFILE%",
        profile["logs"]["stdout"]
            .as_str()
            .context("missing user profile")?
            .trim(),
    );
    fs::write(
        &script,
        format!("@echo off\n\"{program}\\probe.exe\" args 日本語 \"%~1\"\nexit /b %ERRORLEVEL%\n"),
    )?;
    for elevated in [false, true] {
        let mut arguments = vec!["script"];
        if elevated {
            arguments.push("--elevated");
        }
        arguments.extend([
            script.to_str().context("script path is not UTF-8")?,
            "--",
            "argument with spaces",
        ]);
        let result = vm.success(&arguments)?;
        let arguments: Vec<String> = serde_json::from_str(
            result["logs"]["stdout"]
                .as_str()
                .context("missing script stdout")?,
        )?;
        ensure!(
            arguments == ["日本語", "argument with spaces"] && result["logs"]["stderr"] == "",
            "UTF-8 batch contents or arguments changed: {result}"
        );
    }

    let tree = files.join("tree");
    fs::create_dir_all(tree.join("empty"))?;
    fs::write(tree.join("日本語.bin"), [0, 0xff, 1])?;
    let destination = format!(
        r"%ProgramData%\winvm-rs\smoke-{}",
        files
            .file_name()
            .context("missing temporary name")?
            .to_string_lossy()
    );
    vm.success(&[
        "send",
        "--elevated",
        tree.to_str().context("tree path is not UTF-8")?,
        &destination,
    ])?;
    let returned = files.join("tree-returned");
    vm.success(&[
        "get",
        &destination,
        returned.to_str().context("return path is not UTF-8")?,
    ])?;
    ensure!(
        returned.join("empty").is_dir() && fs::read(returned.join("日本語.bin"))? == [0, 0xff, 1],
        "elevated directory transfer changed content"
    );

    Ok(())
}

fn check_authentication(vm: &Vm) -> Result<()> {
    let selected = fs::read_to_string(vm.home.join("selected"))?;
    let state = vm.home.join("states").join(selected.trim());
    let control = state.join("shared/.winvm");
    let heartbeat: Value =
        serde_json::from_slice(&fs::read(control.join("heartbeat-admin.json"))?)?;
    let key = fs::read(state.join("key"))?;
    for tamper_request in [true, false] {
        let id = format!(
            "{:032x}",
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_nanos()
        );
        let directory = control.join("jobs").join(&id);
        fs::create_dir(&directory)?;
        let mut request = json!({
            "id": id, "session": fs::read_to_string(control.join("session"))?,
            "agent_instance": heartbeat["instance"], "elevated": true, "timeout": 30,
            "deadline_uptime_ms": heartbeat["uptime_ms"].as_u64().context("missing guest uptime")? + 30000,
            "operation": "send", "destination": format!(r"%ProgramData%\winvm-rs\rejected-{id}"),
            "replace": false, "manifest": {"sha256": hex(&Sha256::digest(b"authorized"))}
        });
        let mut mac = Hmac::<Sha256>::new_from_slice(&key)?;
        mac.update(&serde_json::to_vec(&request)?);
        let signature = mac.finalize().into_bytes();
        let signature = hex(&signature);
        if tamper_request {
            request["destination"] = json!(r"%ProgramData%\winvm-rs\unauthorized");
        }
        fs::write(
            directory.join("request.json"),
            serde_json::to_vec(&request)?,
        )?;
        fs::write(directory.join("request.mac"), signature)?;
        fs::write(directory.join("payload"), b"tampered")?;
        fs::write(directory.join("ready"), b"")?;
        if tamper_request {
            thread::sleep(Duration::from_secs(2));
            ensure!(
                !directory.join("claimed").exists() && !directory.join("result.json").exists(),
                "helper accepted an invalid request signature"
            );
            fs::remove_file(directory.join("ready"))?;
        } else {
            let result = vm.call(&["jobs", "wait", &id, "--timeout", "15"])?;
            let result: Value = serde_json::from_slice(&result.stdout)?;
            ensure!(
                result["job"]["phase"] == "failed"
                    && result["job"]["error"]
                        .as_str()
                        .unwrap_or_default()
                        .contains("content changed"),
                "helper accepted unsigned transfer bytes: {result}"
            );
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut output, byte| {
        let _ = write!(output, "{byte:02x}");
        output
    })
}

fn check_processes(vm: &Vm, guest: &str) -> Result<()> {
    let orphan = vm.probe(guest, &["orphan"])?;
    let child = orphan["logs"]["stdout"]
        .as_str()
        .context("missing child pid")?
        .trim();
    assert_process_gone(vm, child)?;
    let timeout = vm.call(&[
        "exec",
        "--timeout",
        "2",
        "--cwd",
        guest,
        "--",
        ".\\probe.exe",
        "tree",
    ])?;
    ensure!(
        timeout.status.code() == Some(1),
        "timeout must fail the command"
    );
    let timeout: Value = serde_json::from_slice(&timeout.stdout)?;
    ensure!(
        timeout["job"]["phase"] == "timed_out",
        "job did not report timeout"
    );
    assert_process_gone(
        vm,
        timeout["logs"]["stdout"]
            .as_str()
            .context("missing timed-out child pid")?
            .trim(),
    )?;

    let background = vm.success(&[
        "exec",
        "--detach",
        "--cwd",
        guest,
        "--",
        ".\\probe.exe",
        "tree",
    ])?;
    let id = background["id"].as_str().context("missing background id")?;
    thread::sleep(Duration::from_secs(2));
    vm.success(&["jobs", "cancel", id])?;
    let stopped = vm.call(&["jobs", "wait", id, "--timeout", "15"])?;
    let stopped: Value = serde_json::from_slice(&stopped.stdout)?;
    ensure!(
        stopped["job"]["phase"] == "cancelled",
        "cancellation did not complete"
    );
    assert_process_gone(
        vm,
        stopped["logs"]["stdout"]
            .as_str()
            .context("missing cancelled child pid")?
            .trim(),
    )?;

    Ok(())
}

fn check_desktop(vm: &Vm, guest: &str, files: &std::path::Path) -> Result<()> {
    for elevated in [false, true] {
        let program = format!("{guest}\\probe.exe");
        // SYSTEM has a different USERPROFILE, so use the concrete standard-user path.
        let profile = vm.success(&["exec", "--", "cmd.exe", "/c", "echo", "%USERPROFILE%"])?;
        let program = program.replace(
            "%USERPROFILE%",
            profile["logs"]["stdout"]
                .as_str()
                .context("missing user profile")?
                .trim(),
        );
        let mut command = vec!["launch", "--timeout", "30"];
        if elevated {
            command.push("--elevated");
        }
        command.extend(["--", &program, "gui"]);
        let app = vm.success(&command)?;
        let id = app["id"].as_str().context("missing desktop job id")?;
        thread::sleep(Duration::from_secs(2));
        let app = vm.success(&["jobs", "show", id])?;
        ensure!(
            app["phase"] == "running",
            "desktop application failed: {app}"
        );
        let screenshot = files.join(if elevated {
            "elevated.png"
        } else {
            "desktop.png"
        });
        vm.success(&[
            "screenshot",
            screenshot
                .to_str()
                .context("screenshot path is not UTF-8")?,
        ])?;
        ensure!(
            fs::read(&screenshot)?.starts_with(b"\x89PNG\r\n\x1a\n"),
            "screenshot is not PNG"
        );
        if let Some(artifacts) = env::var_os("WINVM_RS_LIVE_ARTIFACTS") {
            fs::create_dir_all(&artifacts)?;
            fs::copy(
                &screenshot,
                PathBuf::from(artifacts)
                    .join(screenshot.file_name().context("missing screenshot name")?),
            )?;
        }
        vm.success(&["jobs", "cancel", id])?;
    }
    Ok(())
}

fn assert_process_gone(vm: &Vm, pid: &str) -> Result<()> {
    ensure!(
        !pid.is_empty() && pid.bytes().all(|c| c.is_ascii_digit()),
        "invalid child pid: {pid:?}"
    );
    let processes = vm.success(&[
        "exec",
        "--",
        "tasklist.exe",
        "/fi",
        &format!("PID eq {pid}"),
        "/fo",
        "csv",
        "/nh",
    ])?;
    ensure!(
        !processes["logs"]["stdout"]
            .as_str()
            .unwrap_or_default()
            .to_lowercase()
            .contains("probe.exe"),
        "child process {pid} outlived its job"
    );
    Ok(())
}
