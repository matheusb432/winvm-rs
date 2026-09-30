mod cli;
mod output;

use std::{
    io::{self, Write},
    process::{self, ExitCode, Stdio},
    time::Duration,
};

use anyhow::{Context, Result};
use clap::Parser;
use cli::{Cli, Command, Execute, JobOptions, JobsCommand, StateCommand, UiCommand};
use serde_json::json;
use winvm_application::{
    guest::{
        cancel_job, get_job,
        get_job_logs::{self, GetJobLogs},
        list_jobs, prepare_guest,
        request::{Exec, GuestAction, GuestRequest, JobTimeoutSeconds},
        run_guest::{self, RunGuest, RunGuestOk},
        ui::UiAction,
        wait_for_job::WaitForJob,
        wait_for_job_output,
    },
    states::{
        change_state::{self, ChangeState, StateSource},
        list_states,
    },
    vm::{get_status, open_console, start_vm, stop_vm},
};
use winvm_infra::dockur::{Dockur, DockurConfig};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json_output = cli.json;
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
            {
                return ExitCode::SUCCESS;
            }
            if json_output {
                eprintln!("{}", json!({"error": format!("{error:#}")}));
            } else {
                eprintln!("error: {error:#}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<bool> {
    let vm = Dockur::new(DockurConfig::resolve(cli.home)?);
    let structured = cli.json;
    match cli.command {
        Command::Up => {
            if !structured {
                eprintln!("waiting for Windows guest control...");
            }
            output::status(&start_vm::execute((), &vm)?, structured)?;
        }
        Command::Down => {
            output::status(&stop_vm::execute((), &vm)?, structured)?;
        }
        Command::Status => output::status(&get_status::execute((), &vm)?, structured)?,
        Command::Open => open(&vm, structured)?,
        Command::State { command } => change_state(command, &vm, structured)?,
        Command::Exec(exec) => return execute_command(exec, false, &vm, structured),
        Command::Launch(exec) => return execute_command(exec, true, &vm, structured),
        Command::Script {
            options,
            path,
            arguments,
        } => {
            return guest(
                GuestAction::Script { path, arguments },
                options,
                false,
                &vm,
                structured,
            );
        }
        Command::Send {
            options,
            source,
            destination,
            force,
        } => {
            return guest(
                GuestAction::Send {
                    source,
                    destination,
                    replace: force,
                },
                options,
                false,
                &vm,
                structured,
            );
        }
        Command::Get {
            options,
            source,
            destination,
            force,
        } => {
            return guest(
                GuestAction::Get {
                    source,
                    destination,
                    replace: force,
                },
                options,
                false,
                &vm,
                structured,
            );
        }
        Command::Screenshot { destination } => {
            return desktop(GuestAction::Screenshot { destination }, &vm, structured);
        }
        Command::Jobs { command } => return jobs(command, &vm, structured),
        Command::Ui { command } => {
            let action = match command {
                UiCommand::Tree { window } => UiAction::Tree { window },
                UiCommand::Invoke { window, name } => UiAction::Invoke { window, name },
            };
            return desktop(GuestAction::Ui(action), &vm, structured);
        }
        Command::Click { x, y } => {
            return desktop(GuestAction::Ui(UiAction::Click { x, y }), &vm, structured);
        }
        Command::Type { text } => {
            return desktop(GuestAction::Ui(UiAction::Type(text)), &vm, structured);
        }
        Command::Key { combo } => {
            return desktop(GuestAction::Ui(UiAction::Key(combo)), &vm, structured);
        }
        Command::GuestSetup => guest_setup(&vm, structured)?,
    }
    Ok(true)
}

fn open(vm: &Dockur, structured: bool) -> Result<()> {
    let url = open_console::execute((), vm)?;
    process::Command::new("xdg-open")
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("open desktop viewer with xdg-open")?;
    if structured {
        output::json(&json!({"viewer": url}))?;
    } else {
        writeln!(io::stdout(), "{url}")?;
    }
    Ok(())
}

fn desktop(action: GuestAction, vm: &Dockur, structured: bool) -> Result<bool> {
    guest(
        action,
        JobOptions {
            elevated: false,
            timeout_seconds: JobTimeoutSeconds::try_new(30)?,
        },
        false,
        vm,
        structured,
    )
}

fn guest_setup(vm: &Dockur, structured: bool) -> Result<()> {
    let installer = prepare_guest::execute((), vm)?;
    if structured {
        output::json(
            &json!({"installer": installer, "requires_elevation": true, "restarts_windows": true}),
        )?;
    } else {
        writeln!(
            io::stdout(),
            "Run this from an elevated Command Prompt in Windows:\n{installer}\nSetup restarts Windows and signs in as the standard winvm user."
        )?;
    }
    Ok(())
}

fn change_state(command: StateCommand, vm: &Dockur, structured: bool) -> Result<()> {
    let change = match command {
        StateCommand::List => return output::states(&list_states::execute((), vm)?, structured),
        StateCommand::Create { name } => ChangeState::Create {
            name,
            source: StateSource::Fresh,
        },
        StateCommand::Clone { source, name } => ChangeState::Create {
            name,
            source: StateSource::Clone(source),
        },
        StateCommand::Import { name, storage } => ChangeState::Create {
            name,
            source: StateSource::Import(storage),
        },
        StateCommand::Use { name } => ChangeState::Use(name),
        StateCommand::Reset {
            name,
            fresh: _,
            from,
        } => ChangeState::Reset {
            name,
            source: from.map_or(StateSource::Fresh, StateSource::Clone),
        },
        StateCommand::Remove { name } => ChangeState::Remove(name),
    };
    output::states(&change_state::execute(change, vm)?, structured)
}

fn execute_command(exec: Execute, desktop: bool, vm: &Dockur, structured: bool) -> Result<bool> {
    let mut command = exec.command.into_iter();
    let program = command.next().context("missing executable")?;
    let action = GuestAction::Exec(Exec {
        program,
        arguments: command.collect(),
        cwd: exec.cwd,
        environment: exec.environment.into_iter().collect(),
        desktop,
    });
    guest(action, exec.options, exec.detach || desktop, vm, structured)
}

fn guest(
    action: GuestAction,
    options: JobOptions,
    detach: bool,
    vm: &Dockur,
    structured: bool,
) -> Result<bool> {
    let request = GuestRequest::try_new(action, options.elevated, options.timeout_seconds)?;
    match run_guest::execute(
        &RunGuest {
            guest: request,
            detach,
        },
        vm,
        &mut |id| {
            if !structured && !detach {
                eprintln!("job {id}");
            }
        },
    )? {
        RunGuestOk::Submitted(id) => {
            if structured {
                output::json(&json!({"id": id, "phase": "queued"}))?;
            } else {
                writeln!(io::stdout(), "{id}")?;
            }
            Ok(true)
        }
        RunGuestOk::Finished(result) => output::job_result(&result, structured),
    }
}

fn jobs(command: JobsCommand, vm: &Dockur, structured: bool) -> Result<bool> {
    match command {
        JobsCommand::List => output::jobs(&list_jobs::execute((), vm)?, structured)?,
        JobsCommand::Show { id } => {
            if structured {
                output::json(&get_job::execute(&id, vm)?)?;
            } else {
                output::jobs(&[get_job::execute(&id, vm)?], false)?;
            }
        }
        JobsCommand::Logs { id, tail } => {
            output::logs(
                &get_job_logs::execute(
                    &GetJobLogs {
                        id,
                        tail: tail.get(),
                    },
                    vm,
                )?,
                structured,
            )?;
        }
        JobsCommand::Wait {
            id,
            timeout_seconds,
        } => {
            return output::job_result(
                &wait_for_job_output::execute(
                    &WaitForJob {
                        id,
                        timeout: Duration::from_secs(timeout_seconds.into_inner()),
                    },
                    vm,
                )?,
                structured,
            );
        }
        JobsCommand::Cancel { id } => {
            cancel_job::execute(&id, vm)?;
            if structured {
                output::json(&json!({"id": id, "cancellation_requested": true}))?;
            } else {
                writeln!(io::stdout(), "Cancellation requested for {id}")?;
            }
        }
    }
    Ok(true)
}
