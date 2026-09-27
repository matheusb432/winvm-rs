use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, ensure};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use winvm_application::vm::{
    GuestAction, GuestRequest, JobId, JobInfo, JobLogs, JobPhase, ui::UiAction,
};

use super::{
    Dockur,
    filesystem::{atomic_write, copy_tree, hex, lock, random_hex, read_json},
    states::replace_directory,
};

const AGENT: &str = include_str!("../../guest/Agent.cs");
const INSTALL: &str = include_str!("../../guest/install.cmd");

#[derive(Deserialize)]
struct Heartbeat {
    session: String,
    #[serde(default)]
    instance: String,
    #[serde(default)]
    uptime_ms: u64,
    protocol: u32,
    elevated: bool,
}

#[derive(Serialize, Deserialize)]
struct Metadata {
    session: String,
    elevated: bool,
    timeout: u64,
}

impl Dockur {
    pub fn prepare_guest(&self) -> Result<String> {
        let _lock = lock(&self.config.home)?;
        let root = self.state_path(&self.current()?);
        let version = &hex(&Sha256::digest(AGENT.as_bytes()))[..16];
        let setup = root.join(format!("shared/.winvm/setup-{version}"));
        Self::write_setup(&setup, &root)?;
        Ok(format!(
            r"\\host.lan\Data\.winvm\setup-{version}\install.cmd"
        ))
    }

    pub(super) fn prepare_boot(&self) -> Result<()> {
        let root = self.state_path(&self.current()?);
        Self::write_setup(&root.join("oem"), &root)?;
        // Dockur invokes install.bat after Windows setup, before its first normal boot.
        atomic_write(
            &root.join("oem/install.bat"),
            b"@echo off\r\ncall \"%~dp0install.cmd\"\r\n",
        )?;
        let control = root.join("shared/.winvm");
        fs::create_dir_all(control.join("jobs"))?;
        atomic_write(&control.join("session"), random_hex()?.as_bytes())
    }

    fn write_setup(path: &Path, root: &Path) -> Result<()> {
        fs::create_dir_all(path)?;
        atomic_write(&path.join("Agent.cs"), AGENT.as_bytes())?;
        atomic_write(
            &path.join("install.cmd"),
            INSTALL.replace('\n', "\r\n").as_bytes(),
        )?;
        atomic_write(&path.join("key"), &fs::read(root.join("key"))?)
    }

    fn control(&self) -> Result<PathBuf> {
        Ok(self.state_path(&self.current()?).join("shared/.winvm"))
    }

    pub(super) fn is_ready(&self, elevated: bool) -> Result<bool> {
        let control = self.control()?;
        let path = control.join(if elevated {
            "heartbeat-admin.json"
        } else {
            "heartbeat-user.json"
        });
        let Ok(metadata) = path.metadata() else {
            return Ok(false);
        };
        if SystemTime::now()
            .duration_since(metadata.modified()?)
            .unwrap_or(Duration::MAX)
            > Duration::from_secs(5)
        {
            return Ok(false);
        }
        let heartbeat: Heartbeat = read_json(&path)?;
        ensure!(
            heartbeat.protocol == 3,
            "guest helper is outdated; run `guest-setup` and its printed installer, then restart Windows"
        );
        Ok(heartbeat.elevated == elevated
            && heartbeat.session == fs::read_to_string(control.join("session"))?)
    }

    pub(super) fn connect_share(&self) -> Result<bool> {
        let _lock = lock(&self.config.home)?;
        // Dockur generates this configuration when Samba starts. Host writes bypass Samba's
        // leases, so control files require uncached access; links must stay inside the share.
        let script = r"test -s /var/run/samba/smbd.pid || exit 0
if ! grep -q 'winvm-rs control' /etc/samba/smb.conf; then
cat >> /etc/samba/smb.conf <<'CONFIG'

[global]
# winvm-rs control
server min protocol = SMB2_02
follow symlinks = no
wide links = no
smb2 leases = no
oplocks = no
CONFIG
smbcontrol smbd reload-config || exit 1
smbcontrol smbd close-share Data || exit 1
fi
printf ready
";
        Ok(Self::docker(&[
            "exec".into(),
            self.config.settings.container.clone(),
            "sh".into(),
            "-c".into(),
            script.into(),
        ])?
        .trim()
            == "ready")
    }

    pub(super) fn submit_job(&self, request: &GuestRequest) -> Result<JobId> {
        let _lock = lock(&self.config.home)?;
        ensure!(
            self.power()? == winvm_application::vm::PowerState::Running,
            "VM stopped before the command could be submitted"
        );
        let control = self.control()?;
        let id = JobId::try_new(random_hex()?).context("invalid generated job id")?;
        let directory = control.join("jobs").join(id.as_ref());
        fs::create_dir(&directory)?;
        let session = fs::read_to_string(control.join("session"))?;
        let mut payload = self.payload(&directory, request)?;
        ensure!(
            self.is_ready(request.elevated)?,
            "guest control became unavailable while staging this request; retry the command"
        );
        let heartbeat: Heartbeat = read_json(&control.join(if request.elevated {
            "heartbeat-admin.json"
        } else {
            "heartbeat-user.json"
        }))?;
        ensure!(
            heartbeat.protocol == 3
                && heartbeat.session == session
                && heartbeat.elevated == request.elevated,
            "guest control changed while staging this request; retry the command"
        );
        payload["id"] = json!(id);
        payload["session"] = json!(session);
        payload["elevated"] = json!(request.elevated);
        payload["timeout"] = json!(request.timeout.as_secs());
        payload["agent_instance"] = json!(heartbeat.instance);
        payload["deadline_uptime_ms"] = json!(
            heartbeat
                .uptime_ms
                .checked_add(request.timeout.as_secs() * 1000)
                .context("invalid guest uptime")?
        );
        let bytes = serde_json::to_vec(&payload)?;
        ensure!(
            bytes.len() <= 1024 * 1024,
            "request exceeds 1 MiB; split the script or transfer"
        );
        atomic_write(&directory.join("request.json"), &bytes)?;
        atomic_write(
            &directory.join("request.mac"),
            self.sign(&bytes)?.as_bytes(),
        )?;
        atomic_write(&directory.join("ready"), b"")?;
        Ok(id)
    }

    fn payload(&self, directory: &Path, request: &GuestRequest) -> Result<Value> {
        Ok(match &request.action {
            GuestAction::Ui(action) => match action {
                UiAction::Tree { window } => json!({"operation": "ui_tree", "window": window}),
                UiAction::Invoke { window, name } => {
                    json!({"operation": "ui_invoke", "window": window, "name": name})
                }
                UiAction::Click { x, y } => json!({"operation": "click", "x": x, "y": y}),
                UiAction::Type(text) => json!({"operation": "type", "text": text}),
                UiAction::Key(combo) => json!({"operation": "key", "keys": combo}),
            },
            GuestAction::Exec(exec) => {
                json!({"operation": "exec", "program": exec.program, "arguments": exec.arguments,
                "cwd": exec.cwd, "environment": exec.environment, "desktop": exec.desktop})
            }
            GuestAction::Script { path, arguments } => {
                let mut script = String::new();
                File::open(path)?
                    .take(1024 * 1024 + 1)
                    .read_to_string(&mut script)
                    .context("batch scripts must use UTF-8")?;
                ensure!(script.len() <= 1024 * 1024, "script exceeds 1 MiB");
                let script = script
                    .strip_prefix('\u{feff}')
                    .unwrap_or(&script)
                    .replace("\r\n", "\n")
                    .replace('\n', "\r\n");
                json!({"operation": "script", "script": script, "arguments": arguments, "desktop": false})
            }
            GuestAction::Send {
                source,
                destination,
                replace,
            } => {
                let staging = tempfile::tempdir_in(&self.config.home)?;
                let staged = staging.path().join("payload");
                copy_tree(source, &staged)?;
                let manifest = transfer_manifest(&staged, &mut 10_000, 0)?;
                fs::rename(staged, directory.join("payload"))?;
                json!({"operation": "send", "destination": destination, "replace": replace, "manifest": manifest})
            }
            GuestAction::Get { source, .. } => json!({"operation": "get", "source": source}),
            GuestAction::Screenshot { .. } => json!({"operation": "screenshot"}),
        })
    }

    pub(super) fn inspect_job(&self, id: &JobId) -> Result<JobInfo> {
        let control = self.control()?;
        let directory = control.join("jobs").join(id.as_ref());
        let metadata: Metadata = read_json(&directory.join("request.json"))?;
        if directory.join("result.json").exists() {
            return read_json(&directory.join("result.json"));
        }
        let interrupted = fs::read_to_string(control.join("session"))? != metadata.session
            || self.power()? != winvm_application::vm::PowerState::Running;
        if !interrupted && directory.join("running.json").exists() {
            return read_json(&directory.join("running.json"));
        }
        Ok(JobInfo {
            id: id.clone(),
            phase: if interrupted {
                JobPhase::Interrupted
            } else {
                JobPhase::Queued
            },
            exit_code: None,
            pid: None,
            user: None,
            elevated: metadata.elevated,
            error: interrupted.then(|| "VM stopped or restarted before this job completed".into()),
        })
    }

    pub fn jobs(&self) -> Result<Vec<JobInfo>> {
        let path = self.control()?.join("jobs");
        if !path.exists() {
            return Ok(Vec::new());
        }
        let mut jobs = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if !entry.path().join("ready").is_file() {
                continue;
            }
            let id = JobId::try_new(entry.file_name().to_string_lossy().into_owned())
                .context("invalid job directory")?;
            jobs.push(self.inspect_job(&id)?);
        }
        Ok(jobs)
    }

    pub fn logs(&self, id: &JobId, tail: u64) -> Result<JobLogs> {
        let directory = self.control()?.join("jobs").join(id.as_ref());
        ensure!(directory.join("request.json").is_file(), "unknown job {id}");
        let (stdout, stdout_truncated) = read_log(&directory.join("stdout"), tail)?;
        let (stderr, stderr_truncated) = read_log(&directory.join("stderr"), tail)?;
        Ok(JobLogs {
            stdout,
            stderr,
            truncated: stdout_truncated || stderr_truncated,
        })
    }

    pub(super) fn cancel_job(&self, id: &JobId) -> Result<()> {
        let _lock = lock(&self.config.home)?;
        let directory = self.control()?.join("jobs").join(id.as_ref());
        let metadata: Metadata = read_json(&directory.join("request.json"))?;
        let payload = format!("cancel:{}:{id}", metadata.session);
        atomic_write(
            &directory.join("cancel"),
            self.sign(payload.as_bytes())?.as_bytes(),
        )
    }

    fn sign(&self, bytes: &[u8]) -> Result<String> {
        let key = fs::read(self.state_path(&self.current()?).join("key"))?;
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&key).context("invalid request signing key")?;
        mac.update(bytes);
        Ok(hex(&mac.finalize().into_bytes()))
    }

    pub(super) fn collect_transfer(&self, id: &JobId, request: &GuestRequest) -> Result<()> {
        let _lock = lock(&self.config.home)?;
        let (destination, replace) = match &request.action {
            GuestAction::Get {
                destination,
                replace,
                ..
            } => (destination, *replace),
            GuestAction::Screenshot { destination } => (destination, false),
            _ => return Ok(()),
        };
        ensure!(
            replace || !destination.exists(),
            "destination already exists: {}",
            destination.display()
        );
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let staging = tempfile::tempdir_in(parent)?;
        let staged = staging.path().join("payload");
        copy_tree(
            &self
                .control()?
                .join("jobs")
                .join(id.as_ref())
                .join("payload"),
            &staged,
        )?;
        if destination.exists() {
            replace_directory(&staged, destination)?;
        } else {
            fs::rename(staged, destination)?;
        }
        Ok(())
    }
}

fn transfer_manifest(path: &Path, remaining: &mut usize, depth: usize) -> Result<Value> {
    ensure!(
        *remaining > 0 && depth <= 32,
        "transfers support at most 10000 entries and 32 directory levels"
    );
    *remaining -= 1;
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        let mut children = serde_json::Map::new();
        for child in fs::read_dir(path)? {
            let child = child?;
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("transfer names must use UTF-8"))?;
            ensure!(
                !name.contains(['\\', ':']),
                "transfer name is not a Windows filename: {name}"
            );
            children.insert(
                name,
                transfer_manifest(&child.path(), remaining, depth + 1)?,
            );
        }
        return Ok(json!({"children": children}));
    }
    ensure!(
        metadata.is_file(),
        "transfers require regular files or directories"
    );
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(json!({"sha256": hex(&hash.finalize())}))
}

fn read_log(path: &Path, limit: u64) -> Result<(String, bool)> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((String::new(), false));
        }
        Err(error) => return Err(error.into()),
    };
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(limit)))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), size > limit))
}
