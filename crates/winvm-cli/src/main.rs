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
use winvm_application::vm::{
    Exec, GuestAction, GuestRequest, JobInfo, VmClient,
    manage_states::{self, ChangeState, StateSource},
    run_guest,
    ui::UiAction,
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
            vm.start()?;
            if !structured {
                eprintln!("waiting for Windows guest control...");
            }
            run_guest::wait_until_ready(&vm, false)?;
            output::status(&vm.status()?, structured)?;
        }
        Command::Down => {
            vm.stop()?;
            output::status(&vm.status()?, structured)?;
        }
        Command::Status => output::status(&vm.status()?, structured)?,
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
    vm.start()?;
    let url = vm.viewer();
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
            timeout: std::num::NonZeroU64::MIN.saturating_add(29),
        },
        false,
        vm,
        structured,
    )
}

fn guest_setup(vm: &Dockur, structured: bool) -> Result<()> {
    let installer = vm.prepare_guest()?;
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
        StateCommand::List => return output::states(&vm.states()?, structured),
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
    manage_states::execute(change, vm)?;
    output::states(&vm.states()?, structured)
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
    let request = GuestRequest {
        action,
        elevated: options.elevated,
        timeout: Duration::from_secs(options.timeout.get()),
    };
    let id = run_guest::execute(&request, vm)?;
    if detach {
        if structured {
            output::json(&json!({"id": id, "phase": "queued"}))?;
        } else {
            writeln!(io::stdout(), "{id}")?;
        }
        return Ok(true);
    }
    if !structured {
        eprintln!("job {id}");
    }
    let result = run_guest::wait(&id, vm, request.timeout + Duration::from_secs(30))?;
    if result.succeeded() {
        vm.finish_transfer(&id, &request)?;
    }
    show_result(&result, vm, structured)
}

fn jobs(command: JobsCommand, vm: &Dockur, structured: bool) -> Result<bool> {
    match command {
        JobsCommand::List => output::jobs(&vm.jobs()?, structured)?,
        JobsCommand::Show { id } => {
            if structured {
                output::json(&vm.job(&id)?)?;
            } else {
                output::jobs(&[vm.job(&id)?], false)?;
            }
        }
        JobsCommand::Logs { id, tail } => {
            let logs = vm.logs(&id, tail.get().min(64 * 1024 * 1024))?;
            if structured {
                output::json(&logs)?;
            } else {
                io::stdout().write_all(logs.stdout.as_bytes())?;
                io::stderr().write_all(logs.stderr.as_bytes())?;
            }
        }
        JobsCommand::Wait { id, timeout } => {
            return show_result(
                &run_guest::wait(&id, vm, Duration::from_secs(timeout.get()))?,
                vm,
                structured,
            );
        }
        JobsCommand::Cancel { id } => {
            vm.cancel(&id)?;
            if structured {
                output::json(&json!({"id": id, "cancellation_requested": true}))?;
            } else {
                writeln!(io::stdout(), "Cancellation requested for {id}")?;
            }
        }
    }
    Ok(true)
}

fn show_result(result: &JobInfo, vm: &Dockur, structured: bool) -> Result<bool> {
    let logs = vm.logs(&result.id, 64 * 1024 * 1024)?;
    if structured {
        output::json(&json!({"job": result, "logs": logs}))?;
    } else {
        io::stdout().write_all(logs.stdout.as_bytes())?;
        io::stderr().write_all(logs.stderr.as_bytes())?;
        if !result.succeeded() {
            eprintln!(
                "job {}: {:?}, guest exit code {:?}{}",
                result.id,
                result.phase,
                result.exit_code,
                result
                    .error
                    .as_ref()
                    .map_or(String::new(), |error| format!(": {error}"))
            );
        }
    }
    Ok(result.succeeded())
}
