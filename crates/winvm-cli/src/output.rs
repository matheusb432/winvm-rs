use std::io::{self, Write};

use anyhow::Result;
use serde::Serialize;
use winvm_application::{
    guest::{JobInfo, JobLogs, JobOutput},
    states::StateInfo,
    vm::VmStatus,
};

pub(super) fn json(value: &impl Serialize) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, value)?;
    writeln!(stdout)?;
    Ok(())
}

pub(super) fn status(status: &VmStatus, structured: bool) -> Result<()> {
    if structured {
        return json(status);
    }
    let mut stdout = io::stdout().lock();
    writeln!(
        stdout,
        "State:   {}",
        status.state.as_ref().map_or("none", AsRef::as_ref)
    )?;
    writeln!(stdout, "VM:      {:?}", status.power)?;
    writeln!(
        stdout,
        "Guest:   {}",
        if status.guest_ready {
            "ready"
        } else {
            "not ready"
        }
    )?;
    writeln!(stdout, "Desktop: {}", status.viewer)?;
    Ok(())
}

pub(super) fn states(states: &[StateInfo], structured: bool) -> Result<()> {
    if structured {
        return json(&states);
    }
    let mut stdout = io::stdout().lock();
    if states.is_empty() {
        writeln!(stdout, "No states. Create one with `state create default`.")?;
    } else {
        writeln!(stdout, "  {:24} {:12} STORAGE", "STATE", "WINDOWS")?;
        for state in states {
            writeln!(
                stdout,
                "{} {:24} {:12} {}",
                if state.selected { "*" } else { " " },
                state.name,
                if state.installed {
                    "installed"
                } else {
                    "fresh"
                },
                state.storage.display()
            )?;
        }
    }
    Ok(())
}

pub(super) fn jobs(jobs: &[JobInfo], structured: bool) -> Result<()> {
    if structured {
        return json(&jobs);
    }
    let mut stdout = io::stdout().lock();
    if jobs.is_empty() {
        writeln!(stdout, "No jobs in the selected state.")?;
    }
    for job in jobs {
        writeln!(
            stdout,
            "{}  {:12?}  pid={}  exit={}  {}",
            job.id,
            job.phase,
            job.pid.map_or_else(|| "-".into(), |pid| pid.to_string()),
            job.exit_code
                .map_or_else(|| "-".into(), |code| code.to_string()),
            job.user.as_deref().unwrap_or("waiting")
        )?;
        if let Some(error) = &job.error {
            writeln!(stdout, "  {error}")?;
        }
    }
    Ok(())
}

pub(super) fn logs(logs: &JobLogs, structured: bool) -> Result<()> {
    if structured {
        return json(logs);
    }
    io::stdout().write_all(logs.stdout.as_bytes())?;
    io::stderr().write_all(logs.stderr.as_bytes())?;
    Ok(())
}

pub(super) fn job_result(result: &JobOutput, structured: bool) -> Result<bool> {
    if structured {
        json(result)?;
    } else {
        logs(&result.logs, false)?;
        let job = &result.job;
        if !job.succeeded() {
            eprintln!(
                "job {}: {:?}, guest exit code {:?}{}",
                job.id,
                job.phase,
                job.exit_code,
                job.error
                    .as_ref()
                    .map_or(String::new(), |error| format!(": {error}"))
            );
        }
    }
    Ok(result.job.succeeded())
}
