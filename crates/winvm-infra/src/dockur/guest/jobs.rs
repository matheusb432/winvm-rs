use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use winvm_application::guest::{
    JobId, JobInfo, JobLogs, JobPhase,
    request::{GuestAction, GuestRequest},
    ui::{InputText, KeyCombo, UiAction, UiName},
};

use super::{Dockur, Heartbeat, transfers};
use crate::dockur::filesystem::{atomic_write, hex, lock, random_hex, read_json};

#[derive(Serialize)]
struct GuestJobRequest<'request> {
    id: &'request JobId,
    session: &'request str,
    elevated: bool,
    timeout: u64,
    agent_instance: &'request str,
    deadline_uptime_ms: u64,
    #[serde(flatten)]
    action: GuestJobAction<'request>,
}

#[derive(Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
enum GuestJobAction<'request> {
    UiTree {
        window: &'request Option<UiName>,
    },
    UiInvoke {
        window: &'request UiName,
        name: &'request UiName,
    },
    Click {
        x: i32,
        y: i32,
    },
    Type {
        text: &'request InputText,
    },
    Key {
        keys: &'request KeyCombo,
    },
    Exec {
        program: &'request str,
        arguments: &'request [String],
        cwd: Option<&'request str>,
        environment: &'request BTreeMap<String, String>,
        desktop: bool,
    },
    Script {
        script: String,
        arguments: &'request [String],
        desktop: bool,
    },
    Send {
        destination: &'request str,
        replace: bool,
        manifest: transfers::TransferManifest,
    },
    Get {
        source: &'request str,
    },
    Screenshot,
}

#[derive(Deserialize)]
struct Metadata {
    id: JobId,
    session: String,
    elevated: bool,
}

impl Metadata {
    fn read(directory: &Path, id: &JobId) -> Result<Self> {
        let path = directory.join("request.json");
        let metadata: Self = read_json(&path)?;
        ensure!(
            metadata.id == *id,
            "{} has an unexpected job id; expected {id}",
            path.display()
        );
        Ok(metadata)
    }
}

#[derive(Clone, Copy)]
enum JobRecordKind {
    Running,
    Finished,
}

impl JobRecordKind {
    fn read(self, directory: &Path, id: &JobId, elevated: bool) -> Result<Option<JobInfo>> {
        let path = directory.join(match self {
            Self::Running => "running.json",
            Self::Finished => "result.json",
        });
        let job: JobInfo = match read_json(&path) {
            Ok(job) => job,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        ensure!(
            job.id == *id,
            "{} has an unexpected job id; expected {id}",
            path.display()
        );
        ensure!(
            job.elevated == elevated,
            "{} has an unexpected execution identity",
            path.display()
        );
        let phase_valid = match self {
            Self::Running => job.phase == JobPhase::Running,
            Self::Finished => job.phase.is_finished(),
        };
        ensure!(
            phase_valid,
            "{} has an unexpected job phase: {:?}",
            path.display(),
            job.phase
        );
        Ok(Some(job))
    }
}

impl Dockur {
    pub(in crate::dockur) fn submit_job(&self, request: &GuestRequest) -> Result<JobId> {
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
        let action = self.request_payload(&directory, request)?;
        let heartbeat = Heartbeat::read(&control, request.elevated())?.context(
            "guest control became unavailable while staging this request; retry the command",
        )?;
        ensure!(
            heartbeat.session == session && heartbeat.elevated == request.elevated(),
            "guest control changed while staging this request; retry the command"
        );
        let timeout_seconds = request.timeout_seconds().into_inner();
        let payload = GuestJobRequest {
            id: &id,
            session: &session,
            elevated: request.elevated(),
            timeout: timeout_seconds,
            agent_instance: &heartbeat.instance,
            deadline_uptime_ms: heartbeat
                .uptime_ms
                .checked_add(timeout_seconds * 1000)
                .context("invalid guest uptime")?,
            action,
        };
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

    fn request_payload<'request>(
        &self,
        directory: &Path,
        request: &'request GuestRequest,
    ) -> Result<GuestJobAction<'request>> {
        Ok(match request.action() {
            GuestAction::Ui(action) => match action {
                UiAction::Tree { window } => GuestJobAction::UiTree { window },
                UiAction::Invoke { window, name } => GuestJobAction::UiInvoke { window, name },
                UiAction::Click { x, y } => GuestJobAction::Click { x: *x, y: *y },
                UiAction::Type(text) => GuestJobAction::Type { text },
                UiAction::Key(keys) => GuestJobAction::Key { keys },
            },
            GuestAction::Exec(exec) => GuestJobAction::Exec {
                program: &exec.program,
                arguments: &exec.arguments,
                cwd: exec.cwd.as_deref(),
                environment: &exec.environment,
                desktop: exec.desktop,
            },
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
                GuestJobAction::Script {
                    script,
                    arguments,
                    desktop: false,
                }
            }
            GuestAction::Send {
                source,
                destination,
                replace,
            } => {
                let manifest = transfers::stage_upload(&self.config.home, directory, source)?;
                GuestJobAction::Send {
                    destination,
                    replace: *replace,
                    manifest,
                }
            }
            GuestAction::Get { source, .. } => GuestJobAction::Get { source },
            GuestAction::Screenshot { .. } => GuestJobAction::Screenshot,
        })
    }

    pub(in crate::dockur) fn inspect_job(&self, id: &JobId) -> Result<JobInfo> {
        let control = self.control()?;
        let directory = control.join("jobs").join(id.as_ref());
        let metadata = Metadata::read(&directory, id)?;
        if let Some(job) = JobRecordKind::Finished.read(&directory, id, metadata.elevated)? {
            return Ok(job);
        }
        let interrupted = fs::read_to_string(control.join("session"))? != metadata.session
            || self.power()? != winvm_application::vm::PowerState::Running;
        if !interrupted
            && let Some(job) = JobRecordKind::Running.read(&directory, id, metadata.elevated)?
        {
            return Ok(job);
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

    pub(in crate::dockur) fn list_jobs(&self) -> Result<Vec<JobInfo>> {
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

    pub(in crate::dockur) fn read_job_logs(&self, id: &JobId, tail: u64) -> Result<JobLogs> {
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

    pub(in crate::dockur) fn cancel_job(&self, id: &JobId) -> Result<()> {
        let _lock = lock(&self.config.home)?;
        let directory = self.control()?.join("jobs").join(id.as_ref());
        let metadata = Metadata::read(&directory, id)?;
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
