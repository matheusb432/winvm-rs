use assert_cmd::Command;
use predicates::str::contains;

fn winvm() -> Command {
    Command::new(env!("CARGO_BIN_EXE_winvm-rs"))
}

#[test]
fn usage_errors_do_not_resolve_configuration() {
    for arguments in [
        vec![],
        vec!["unknown"],
        vec!["state", "reset", "default"],
        vec!["state", "reset", "default", "--fresh", "--from", "base"],
        vec!["exec"],
        vec!["exec", "--timeout", "0", "--", "whoami"],
        vec!["exec", "--timeout", "0.5", "--", "whoami"],
        vec!["exec", "--timeout", "604801", "--", "whoami"],
        vec!["exec", "--timeout", "18446744073709551615", "--", "whoami"],
        vec!["jobs", "show", "../escape"],
        vec![
            "jobs",
            "wait",
            "0123456789abcdef0123456789abcdef",
            "--timeout",
            "604801",
        ],
        vec!["ui"],
        vec!["ui", "invoke", "--window", "Notepad"],
        vec!["ui", "tree", "--window", ""],
        vec!["ui", "tree", "--elevated"],
        vec!["click", "1"],
        vec!["click", "2147483648", "0"],
        vec!["type", "--elevated", "text"],
        vec!["key", "Ctrl+Ctrl+A"],
        vec!["key", "Ctrl+Unsupported"],
    ] {
        winvm()
            .args(arguments)
            .env("WINVM_RS_HOME", "invalid-relative-home")
            .assert()
            .code(2);
    }
}

#[test]
fn help_describes_toolbox_commands() {
    winvm()
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("state"))
        .stdout(contains("exec"))
        .stdout(contains("jobs"))
        .stdout(contains("screenshot"));
    winvm()
        .args(["ui", "tree", "--help"])
        .assert()
        .success()
        .stdout(contains("--window"));
    winvm()
        .args(["ui", "invoke", "--help"])
        .assert()
        .success()
        .stdout(contains("--name"));
    winvm().arg("--version").assert().success();
}

#[test]
fn configuration_errors_are_json_on_stderr_only() {
    winvm()
        .args(["--home", "relative", "--json", "status"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(contains("\"error\":"))
        .stderr(contains("absolute directory"));
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::Path,
        thread,
        time::{Duration, Instant},
    };

    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::*;

    struct Home {
        root: TempDir,
    }

    impl Home {
        fn new() -> std::io::Result<Self> {
            let root = tempfile::tempdir()?;
            fs::write(root.path().join("config.toml"), "container = 'test-vm'")?;
            let bins = root.path().join("bin");
            fs::create_dir(&bins)?;
            let docker = bins.join("docker");
            fs::write(
                &docker,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$WINVM_TEST_HOME/docker-calls\"\ncase \"$1\" in\ninspect) if [ \"$2\" = foreign ]; then cat \"$WINVM_TEST_HOME/foreign.json\"; elif [ -f \"$WINVM_TEST_HOME/container.json\" ]; then cat \"$WINVM_TEST_HOME/container.json\"; else echo 'No such container' >&2; exit 1; fi;;\nps) if [ -f \"$WINVM_TEST_HOME/foreign.json\" ]; then printf foreign; fi;;\nexec) printf ready;;\nrm) rm \"$WINVM_TEST_HOME/container.json\";;\n*) echo 'unexpected Docker mutation' >&2; exit 1;;\nesac\n",
            )?;
            fs::set_permissions(docker, fs::Permissions::from_mode(0o755))?;
            Ok(Self { root })
        }

        fn command(&self) -> Command {
            let mut command = self.command_plain();
            command.arg("--json");
            command
        }

        fn command_plain(&self) -> Command {
            let mut command = winvm();
            command
                .arg("--home")
                .arg(self.root.path())
                .env("WINVM_TEST_HOME", self.root.path())
                .env("DOCKER_HOST", "unix:///test")
                .env_remove("DOCKER_CONTEXT")
                .env(
                    "PATH",
                    format!("{}:/usr/bin:/bin", self.root.path().join("bin").display()),
                );
            command
        }

        fn create(&self, name: &str) {
            self.command()
                .args(["state", "create", name])
                .assert()
                .success();
        }

        fn state(&self, name: &str) -> std::path::PathBuf {
            self.root.path().join("states").join(name)
        }

        fn running(&self, name: &str, owner: &Path) -> std::io::Result<()> {
            fs::write(self.root.path().join("container.json"), json!([{
                "State": {"Running": true, "Status": "running"},
                "Config": {"Labels": {"io.winvm-rs.home": owner}},
                "Mounts": [{"Source": self.state(name).join("storage"), "Destination": "/storage"}]
            }]).to_string())
        }

        fn guest_control(&self) -> std::io::Result<std::path::PathBuf> {
            self.create("base");
            self.running("base", self.root.path())?;
            let control = self.state("base").join("shared/.winvm");
            fs::create_dir_all(control.join("jobs"))?;
            fs::write(control.join("session"), "boot-one")?;
            fs::write(
                control.join("heartbeat-user.json"),
                json!({"session":"boot-one", "instance":"agent-one", "protocol":3,"elevated":false}).to_string(),
            )?;
            Ok(control)
        }
    }

    #[test]
    fn ui_commands_use_protocol_three_and_preserve_json_stdout() {
        let cases = [
            (
                vec!["ui", "tree"],
                json!({"operation":"ui_tree", "window":null}),
            ),
            (
                vec!["ui", "tree", "--window", "日本語"],
                json!({"operation":"ui_tree", "window":"日本語"}),
            ),
            (
                vec!["ui", "invoke", "--window", "Notepad", "--name", "File"],
                json!({"operation":"ui_invoke", "window":"Notepad", "name":"File"}),
            ),
            (
                vec!["click", "-10", "200"],
                json!({"operation":"click", "x":-10, "y":200}),
            ),
            (
                vec!["type", "日本語 %PATH%\n"],
                json!({"operation":"type", "text":"日本語 %PATH%\n"}),
            ),
            (
                vec!["key", "Ctrl+Shift+S"],
                json!({"operation":"key", "keys":[17,16,83]}),
            ),
        ];
        for (arguments, expected) in cases {
            let home = Home::new().unwrap();
            let control = home.guest_control().unwrap();
            let worker = thread::spawn(move || {
                let path = pending_job(&control).unwrap();
                let request: Value =
                    serde_json::from_slice(&fs::read(path.join("request.json")).unwrap()).unwrap();
                assert!(
                    expected
                        .as_object()
                        .unwrap()
                        .iter()
                        .all(|(key, value)| &request[key] == value),
                    "unexpected request: {request}, expected fields: {expected}"
                );
                assert_eq!(request["elevated"], false);
                assert_eq!(request["timeout"], 30);
                fs::write(
                    path.join("stdout"),
                    "{\"elements\":[],\"truncated\":false}\n",
                )
                .unwrap();
                write_guest_result(&path, &request, "exited", Some(0), None).unwrap();
            });
            home.command_plain()
                .args(arguments)
                .assert()
                .success()
                .stdout("{\"elements\":[],\"truncated\":false}\n")
                .stderr(contains("job "));
            worker.join().unwrap();
        }
    }

    #[test]
    fn named_states_copy_complete_storage_and_preserve_the_source() {
        let home = Home::new().unwrap();
        home.create("base");
        for (file, value) in [
            ("data.img", "disk"),
            ("windows.vars", "firmware"),
            ("windows.mac", "identity"),
        ] {
            fs::write(home.state("base").join("storage").join(file), value).unwrap();
        }
        home.command()
            .args(["state", "clone", "base", "work"])
            .assert()
            .success();
        assert_eq!(
            fs::read(home.state("base").join("key")).unwrap(),
            fs::read(home.state("work").join("key")).unwrap()
        );
        assert_eq!(
            fs::read_to_string(home.state("work").join("storage/windows.vars")).unwrap(),
            "firmware"
        );
        home.command()
            .args(["state", "use", "work"])
            .assert()
            .success();
        home.command()
            .args(["state", "reset", "work", "--fresh"])
            .assert()
            .success();
        assert!(!home.state("work").join("storage/data.img").exists());
        assert_eq!(
            fs::read_to_string(home.state("base").join("storage/data.img")).unwrap(),
            "disk"
        );
        assert_eq!(
            fs::read_to_string(home.root.path().join("selected")).unwrap(),
            "work"
        );
        home.command()
            .args(["state", "reset", "work", "--from", "base"])
            .assert()
            .success();
        assert_eq!(
            fs::read_to_string(home.state("work").join("storage/windows.mac")).unwrap(),
            "identity"
        );
        home.command()
            .args(["state", "remove", "work"])
            .assert()
            .code(1)
            .stderr(contains("select another state"));
    }

    #[test]
    fn a_running_vm_blocks_disk_mutations_without_touching_storage() {
        let home = Home::new().unwrap();
        home.create("base");
        home.create("other");
        home.running("base", home.root.path()).unwrap();
        for arguments in [
            vec!["state", "use", "other"],
            vec!["state", "clone", "base", "copy"],
            vec!["state", "reset", "base", "--fresh"],
            vec!["state", "remove", "other"],
        ] {
            home.command()
                .args(arguments)
                .assert()
                .code(1)
                .stderr(contains("stop the VM"));
        }
        assert!(!home.state("copy").exists());
        assert_eq!(
            fs::read_to_string(home.root.path().join("selected")).unwrap(),
            "base"
        );
        assert!(home.state("other").is_dir());
        let calls = fs::read_to_string(home.root.path().join("docker-calls")).unwrap();
        assert!(
            !calls
                .lines()
                .any(|line| line.starts_with("rm ") || line.starts_with("stop "))
        );
    }

    #[test]
    fn failed_clone_leaves_the_existing_state_and_selection_intact() {
        let home = Home::new().unwrap();
        home.create("base");
        home.create("work");
        fs::write(home.state("work").join("storage/data.img"), "keep").unwrap();
        let copier = home.root.path().join("bin/cp");
        fs::write(
            &copier,
            "#!/bin/sh\necho 'simulated full disk' >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(copier, fs::Permissions::from_mode(0o755)).unwrap();
        home.command()
            .args(["state", "reset", "work", "--from", "base"])
            .assert()
            .code(1)
            .stderr(contains("simulated full disk"));
        assert_eq!(
            fs::read_to_string(home.state("work").join("storage/data.img")).unwrap(),
            "keep"
        );
        assert_eq!(
            fs::read_to_string(home.root.path().join("selected")).unwrap(),
            "base"
        );
    }

    #[test]
    fn runtime_home_works_from_an_unrelated_directory_without_docker() {
        let home = Home::new().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        home.command()
            .args(["state", "create", "fresh"])
            .current_dir(elsewhere.path())
            .env("PATH", "")
            .assert()
            .success();
        home.command()
            .args(["state", "list"])
            .current_dir(elsewhere.path())
            .env("PATH", "")
            .assert()
            .success()
            .stdout(contains("fresh"));
        assert!(home.state("fresh").join("storage").is_dir());
        assert!(!elsewhere.path().join(".winvm-rs").exists());
    }

    #[test]
    fn legacy_containers_are_never_adopted_or_stopped_implicitly() {
        let home = Home::new().unwrap();
        home.create("base");
        home.running("base", Path::new("/some/other/home")).unwrap();
        home.command()
            .arg("down")
            .assert()
            .code(1)
            .stderr(contains("belongs to another home"));
        assert!(
            !fs::read_to_string(home.root.path().join("docker-calls"))
                .unwrap()
                .contains("stop")
        );
    }

    #[test]
    fn invalid_guest_input_does_not_start_windows() {
        let home = Home::new().unwrap();
        home.create("base");
        for arguments in [
            vec!["script", "invalid.txt"],
            vec!["script", "setup.cmd", "--", "%PATH%"],
            vec!["script", "missing.cmd"],
            vec!["send", "missing-file", "%USERPROFILE%\\upload"],
            vec!["get", "", "download"],
        ] {
            home.command().args(arguments).assert().code(1);
        }
        assert!(!home.root.path().join("docker-calls").exists());
    }

    #[test]
    fn startup_refuses_storage_mounted_by_another_container_before_changing_session() {
        let home = Home::new().unwrap();
        home.create("base");
        home.running("base", home.root.path()).unwrap();
        fs::rename(
            home.root.path().join("container.json"),
            home.root.path().join("foreign.json"),
        )
        .unwrap();
        let control = home.state("base").join("shared/.winvm");
        fs::create_dir_all(&control).unwrap();
        fs::write(control.join("session"), "active-session").unwrap();
        home.command()
            .arg("up")
            .assert()
            .code(1)
            .stderr(contains("mounted by a running container"));
        assert_eq!(
            fs::read_to_string(control.join("session")).unwrap(),
            "active-session"
        );
        assert!(
            !fs::read_to_string(home.root.path().join("docker-calls"))
                .unwrap()
                .lines()
                .any(|line| line.starts_with("run "))
        );
    }

    #[test]
    fn viewer_uses_the_configured_address_and_maps_unspecified_to_loopback() {
        let home = Home::new().unwrap();
        for (bind, address) in [("127.0.0.2", "127.0.0.2"), ("0.0.0.0", "127.0.0.1")] {
            fs::write(
                home.root.path().join("config.toml"),
                format!("bind = '{bind}'\nweb_port = 18006\n"),
            )
            .unwrap();
            home.command()
                .arg("status")
                .assert()
                .success()
                .stdout(contains(format!("http://{address}:18006")));
        }
    }

    #[test]
    fn readiness_requires_a_fresh_heartbeat_for_the_current_user_session() {
        let home = Home::new().unwrap();
        let control = home.guest_control().unwrap();
        let heartbeat = control.join("heartbeat-user.json");
        for (session, elevated, expected) in [
            ("boot-one", false, true),
            ("previous-boot", false, false),
            ("boot-one", true, false),
        ] {
            fs::write(
                &heartbeat,
                json!({"session":session, "protocol":3, "elevated":elevated}).to_string(),
            )
            .unwrap();
            let output = home
                .command()
                .arg("status")
                .assert()
                .success()
                .get_output()
                .stdout
                .clone();
            assert_eq!(
                serde_json::from_slice::<Value>(&output).unwrap()["guest_ready"],
                expected
            );
        }
        fs::write(
            &heartbeat,
            json!({"session":"boot-one", "protocol":3, "elevated":false}).to_string(),
        )
        .unwrap();
        fs::File::options()
            .write(true)
            .open(&heartbeat)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(10))
            .unwrap();
        home.command()
            .arg("status")
            .assert()
            .success()
            .stdout(contains("\"guest_ready\":false"));
        fs::remove_file(&heartbeat).unwrap();
        home.command()
            .arg("status")
            .assert()
            .success()
            .stdout(contains("\"guest_ready\":false"));
        fs::write(
            &heartbeat,
            json!({"session":"boot-one", "protocol":2, "elevated":false}).to_string(),
        )
        .unwrap();
        home.command()
            .arg("status")
            .assert()
            .code(1)
            .stderr(contains("guest helper is outdated"));
    }

    #[test]
    fn guest_arguments_results_and_exit_codes_survive_the_cli_boundary() {
        let home = Home::new().unwrap();
        let worker_control = home.guest_control().unwrap();
        let worker = thread::spawn(move || {
            let path = pending_job(&worker_control).unwrap();
            let request: Value =
                serde_json::from_slice(&fs::read(path.join("request.json")).unwrap()).unwrap();
            assert_eq!(
                request["arguments"],
                json!(["a b", "quote\"", "$HOME", "--flag"])
            );
            assert_eq!(request["elevated"], false);
            assert_eq!(request["session"], "boot-one");
            fs::write(path.join("stdout"), "native output\n").unwrap();
            fs::write(path.join("stderr"), "native error\n").unwrap();
            write_guest_result(&path, &request, "exited", Some(7), None).unwrap();
        });
        let output = home
            .command()
            .args([
                "exec",
                "--",
                "program.exe",
                "a b",
                "quote\"",
                "$HOME",
                "--flag",
            ])
            .assert()
            .code(1)
            .stdout(contains("native output"))
            .stdout(contains("\"exit_code\":7"))
            .get_output()
            .stdout
            .clone();
        worker.join().unwrap();
        let outcome: Value = serde_json::from_slice(&output).unwrap();
        let id = outcome["job"]["id"].as_str().unwrap();
        let waited = home
            .command()
            .args(["jobs", "wait", id, "--timeout", "1"])
            .assert()
            .code(1)
            .get_output()
            .stdout
            .clone();
        assert_eq!(serde_json::from_slice::<Value>(&waited).unwrap(), outcome);
        let logs = home
            .command()
            .args(["jobs", "logs", id, "--tail", "4"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        assert_eq!(
            serde_json::from_slice::<Value>(&logs).unwrap(),
            json!({
                "stdout": "put\n", "stderr": "ror\n", "truncated": true,
            })
        );
    }

    #[test]
    fn transfers_publish_only_successful_guest_results() {
        for (phase, exit_code) in [("exited", Some(0)), ("exited", Some(7)), ("failed", None)] {
            let home = Home::new().unwrap();
            let control = home.guest_control().unwrap();
            let destination = home.root.path().join("download");
            let worker = thread::spawn(move || {
                let path = pending_job(&control).unwrap();
                let request: Value =
                    serde_json::from_slice(&fs::read(path.join("request.json")).unwrap()).unwrap();
                assert_eq!(request["operation"], "get");
                fs::write(path.join("payload"), "downloaded bytes").unwrap();
                write_guest_result(&path, &request, phase, exit_code, None).unwrap();
            });
            let succeeded = phase == "exited" && exit_code == Some(0);
            home.command()
                .args(["get", "%USERPROFILE%\\document.txt"])
                .arg(&destination)
                .assert()
                .code(i32::from(!succeeded));
            worker.join().unwrap();
            if succeeded {
                assert_eq!(
                    fs::read_to_string(&destination).unwrap(),
                    "downloaded bytes"
                );
            } else {
                assert!(!destination.exists());
            }
        }
    }

    #[test]
    fn scripts_uploads_and_screenshots_preserve_the_guest_protocol() {
        for (operation, mut expected, timeout_seconds, payload) in [
            (
                "script",
                json!({"operation":"script", "script":"@echo off\r\n@echo 日本語\r\n", "arguments":["literal argument"], "desktop":false}),
                300,
                None,
            ),
            (
                "send",
                json!({"operation":"send", "destination":"%USERPROFILE%\\upload", "replace":true, "manifest":{"children":{
                    "日本語.txt":{"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},
                    "empty":{"children":{}},
                }}}),
                300,
                None,
            ),
            (
                "screenshot",
                json!({"operation":"screenshot"}),
                30,
                Some(&b"\x89PNG\r\n\x1a\nfixture"[..]),
            ),
        ] {
            let home = Home::new().unwrap();
            let control = home.guest_control().unwrap();
            let source = home.root.path().join("input.cmd");
            fs::write(&source, "\u{feff}@echo off\n@echo 日本語\n").unwrap();
            let upload = home.root.path().join("upload");
            fs::create_dir(&upload).unwrap();
            fs::write(upload.join("日本語.txt"), "abc").unwrap();
            fs::create_dir(upload.join("empty")).unwrap();
            let screenshot = home.root.path().join("screenshot.png");
            let worker = thread::spawn(move || {
                let directory = pending_job(&control).unwrap();
                let request: Value =
                    serde_json::from_slice(&fs::read(directory.join("request.json")).unwrap())
                        .unwrap();
                let fields = expected.as_object_mut().unwrap();
                fields.insert(
                    "id".into(),
                    json!(directory.file_name().unwrap().to_str().unwrap()),
                );
                fields.insert("session".into(), json!("boot-one"));
                fields.insert("elevated".into(), json!(false));
                fields.insert("timeout".into(), json!(timeout_seconds));
                fields.insert("agent_instance".into(), json!("agent-one"));
                fields.insert("deadline_uptime_ms".into(), json!(timeout_seconds * 1000));
                assert_eq!(request, expected);
                write_guest_result(&directory, &request, "exited", Some(0), payload).unwrap();
                directory
            });
            let mut command = home.command();
            match operation {
                "script" => {
                    command
                        .arg("script")
                        .arg(&source)
                        .args(["--", "literal argument"]);
                }
                "send" => {
                    command
                        .arg("send")
                        .arg(&upload)
                        .args(["%USERPROFILE%\\upload", "--force"]);
                }
                _ => {
                    command.arg("screenshot").arg(&screenshot);
                }
            }
            command.assert().success();
            let directory = worker.join().unwrap();
            if operation == "screenshot" {
                assert_eq!(fs::read(screenshot).unwrap(), b"\x89PNG\r\n\x1a\nfixture");
            }
            if operation == "send" {
                assert_eq!(
                    fs::read_to_string(directory.join("payload/日本語.txt")).unwrap(),
                    "abc"
                );
            }
        }
    }

    #[test]
    fn job_records_reject_mismatched_ids_identities_and_phases() {
        let id = "0123456789abcdef0123456789abcdef";
        let other_id = "fedcba9876543210fedcba9876543210";
        for (file, phase, record_id, elevated, message) in [
            (
                "result.json",
                "exited",
                other_id,
                false,
                "unexpected job id",
            ),
            (
                "result.json",
                "exited",
                id,
                true,
                "unexpected execution identity",
            ),
            ("result.json", "running", id, false, "unexpected job phase"),
            ("running.json", "exited", id, false, "unexpected job phase"),
        ] {
            let home = Home::new().unwrap();
            let directory = home.guest_control().unwrap().join("jobs").join(id);
            fs::create_dir(&directory).unwrap();
            fs::write(
                directory.join("request.json"),
                json!({"id":id, "session":"boot-one", "elevated":false}).to_string(),
            )
            .unwrap();
            fs::write(directory.join(file), json!({"id":record_id, "phase":phase, "exit_code":0, "pid":42, "user":"TEST\\winvm", "elevated":elevated, "error":null}).to_string()).unwrap();
            home.command()
                .args(["jobs", "show", id])
                .assert()
                .code(1)
                .stdout("")
                .stderr(contains(message));
        }
    }

    #[test]
    fn cancellation_rejects_request_metadata_from_another_job() {
        let home = Home::new().unwrap();
        let id = "0123456789abcdef0123456789abcdef";
        let directory = home.guest_control().unwrap().join("jobs").join(id);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("request.json"), json!({"id":"fedcba9876543210fedcba9876543210", "session":"boot-one", "elevated":false}).to_string()).unwrap();
        home.command()
            .args(["jobs", "cancel", id])
            .assert()
            .code(1)
            .stderr(contains("unexpected job id"));
        assert!(!directory.join("cancel").exists());
    }

    #[test]
    fn mismatched_job_results_cannot_publish_another_jobs_download() {
        let home = Home::new().unwrap();
        let control = home.guest_control().unwrap();
        let other_id = "fedcba9876543210fedcba9876543210";
        let other_directory = control.join("jobs").join(other_id);
        fs::create_dir(&other_directory).unwrap();
        fs::write(
            other_directory.join("request.json"),
            json!({"id":other_id, "session":"boot-one", "elevated":false}).to_string(),
        )
        .unwrap();
        fs::write(other_directory.join("payload"), "unrelated download").unwrap();
        let destination = home.root.path().join("download");
        let worker = thread::spawn(move || {
            let directory = pending_job(&control).unwrap();
            let result_request = json!({"id":other_id});
            write_guest_result(
                &directory,
                &result_request,
                "exited",
                Some(0),
                Some(b"requested download"),
            )
            .unwrap();
        });
        home.command()
            .args(["get", "%USERPROFILE%\\document.txt"])
            .arg(&destination)
            .assert()
            .code(1)
            .stdout("")
            .stderr(contains("unexpected job id"));
        worker.join().unwrap();
        assert!(!destination.exists());
        assert_eq!(
            fs::read_to_string(other_directory.join("payload")).unwrap(),
            "unrelated download"
        );
    }

    #[test]
    fn detached_guest_commands_return_without_waiting_for_a_result() {
        for timeout_seconds in ["1", "300", "604800"] {
            let home = Home::new().unwrap();
            let control = home.guest_control().unwrap();
            let output = home
                .command()
                .args([
                    "exec",
                    "--detach",
                    "--timeout",
                    timeout_seconds,
                    "--",
                    "whoami",
                ])
                .assert()
                .success()
                .get_output()
                .stdout
                .clone();
            let outcome: Value = serde_json::from_slice(&output).unwrap();
            assert_eq!(outcome["phase"], "queued");
            let directory = control.join("jobs").join(outcome["id"].as_str().unwrap());
            assert!(directory.join("ready").exists());
            assert!(!directory.join("result.json").exists());
            let request: Value =
                serde_json::from_slice(&fs::read(directory.join("request.json")).unwrap()).unwrap();
            assert_eq!(request["timeout"], timeout_seconds.parse::<u64>().unwrap());
        }
    }

    fn write_guest_result(
        directory: &Path,
        request: &Value,
        phase: &str,
        exit_code: Option<i32>,
        payload: Option<&[u8]>,
    ) -> std::io::Result<()> {
        if let Some(payload) = payload {
            fs::write(directory.join("payload"), payload)?;
        }
        fs::write(
            directory.join("result.json"),
            json!({
                "id":request["id"], "phase":phase, "exit_code":exit_code, "pid":42,
                "user":"TEST\\winvm", "elevated":false, "error":null,
            })
            .to_string(),
        )
    }

    fn pending_job(control: &Path) -> std::io::Result<std::path::PathBuf> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let paths = fs::read_dir(control.join("jobs"))?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            if let Some(path) = paths.into_iter().find(|path| path.join("ready").exists()) {
                return Ok(path);
            }
            if Instant::now() >= deadline {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "CLI did not submit a job",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}
