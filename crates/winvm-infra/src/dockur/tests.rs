use std::{
    cell::RefCell, collections::VecDeque, fs, io, net::TcpListener, num::NonZeroU16, path::Path,
    rc::Rc, thread, time::Duration,
};

use tempfile::TempDir;
use winvm_application::vm::{
    VmStatus, create_vm, get_vm_status,
    send_files::{self, ExistingDestinationPolicy, SendFiles, SendFilesError},
    start_vm, stop_vm,
    test_release::{self, TestRelease},
};

use super::{
    Dockur, DockurConfig, JOB_DIRECTORY,
    docker::{CommandOutput, DockerRunner},
};

#[derive(Clone, Default)]
struct ScriptedDocker {
    state: Rc<RefCell<ScriptedDockerState>>,
}

#[derive(Default)]
struct ScriptedDockerState {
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
    fn run(&self, arguments: &[String]) -> io::Result<CommandOutput> {
        let mut state = self.state.borrow_mut();
        state.calls.push(arguments.to_vec());
        state.outputs.pop_front().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "scripted Docker output exhausted",
            )
        })?
    }
}

fn output(code: i32, stdout: &str, stderr: &str) -> CommandOutput {
    CommandOutput {
        code: Some(code),
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
    }
}

fn running_inspection() -> &'static str {
    r#"[{"State":{"Status":"running","Running":true}}]"#
}

fn stopped_inspection() -> &'static str {
    r#"[{"State":{"Status":"exited","Running":false}}]"#
}

fn missing_container(docker: &ScriptedDocker) {
    docker.push(Ok(output(1, "", "No such object: wvm-test")));
}

fn test_config(root: &Path, rdp_port: u16) -> DockurConfig {
    fs::write(root.join("kvm"), "available").unwrap();
    DockurConfig::for_test(root, NonZeroU16::new(rdp_port).unwrap_or(NonZeroU16::MIN))
}

#[test]
fn create_emits_the_dockur_protocol_and_installs_the_guest_runner() {
    let directory = TempDir::new().unwrap();
    let docker = ScriptedDocker::default();
    missing_container(&docker);
    docker.push(Ok(output(0, "container-id\n", "")));
    let vm = Dockur::with_runner(test_config(directory.path(), 9), docker.clone());

    create_vm::execute(&vm).unwrap();

    let calls = docker.calls();
    assert_eq!(calls[0], ["inspect", "--type", "container", "wvm-test"]);
    assert_eq!(calls[1][0], "run");
    for argument in ["VERSION=11l", "RAM_SIZE=8G", "CPU_CORES=4", "DISK_SIZE=96G"] {
        assert!(calls[1].contains(&argument.to_owned()));
    }
    let install = fs::read_to_string(directory.path().join("oem/install.bat")).unwrap();
    let runner = fs::read_to_string(directory.path().join("oem/winvm-rs-runner.cmd")).unwrap();
    assert!(install.contains("%SystemDrive%\\OEM"));
    assert!(runner.contains("\\\\host.lan\\Data\\winvm-rs"));
    assert!(!install.contains("C:\\"));
    assert!(!runner.contains("USERPROFILE"));
}

#[test]
fn lifecycle_operations_translate_docker_state_and_commands() {
    let directory = TempDir::new().unwrap();
    let start_docker = ScriptedDocker::default();
    start_docker.push(Ok(output(0, stopped_inspection(), "")));
    start_docker.push(Ok(output(0, "wvm-test\n", "")));
    let vm = Dockur::with_runner(test_config(directory.path(), 9), start_docker.clone());

    start_vm::execute(&vm).unwrap();

    assert_eq!(start_docker.calls()[1], ["start", "wvm-test"]);

    let stop_docker = ScriptedDocker::default();
    stop_docker.push(Ok(output(0, running_inspection(), "")));
    stop_docker.push(Ok(output(0, "wvm-test\n", "")));
    let vm = Dockur::with_runner(test_config(directory.path(), 9), stop_docker.clone());

    stop_vm::execute(&vm).unwrap();

    assert_eq!(
        stop_docker.calls()[1],
        ["stop", "--time", "120", "wvm-test"]
    );
}

#[test]
fn status_reports_absence_and_guest_readiness() {
    let directory = TempDir::new().unwrap();
    let absent_docker = ScriptedDocker::default();
    missing_container(&absent_docker);
    let vm = Dockur::with_runner(test_config(directory.path(), 9), absent_docker);
    assert_eq!(get_vm_status::execute(&vm).unwrap(), VmStatus::NotCreated);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(0, running_inspection(), "")));
    let vm = Dockur::with_runner(
        test_config(directory.path(), listener.local_addr().unwrap().port()),
        docker,
    );
    assert_eq!(get_vm_status::execute(&vm).unwrap(), VmStatus::Running);
}

#[test]
fn status_rejects_an_empty_successful_docker_inspection() {
    let directory = TempDir::new().unwrap();
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(0, "[]", "")));
    let vm = Dockur::with_runner(test_config(directory.path(), 9), docker);

    let error = get_vm_status::execute(&vm).unwrap_err();

    assert!(error.to_string().contains("returned no containers"));
}

#[test]
fn send_refreshes_files_in_the_configured_shared_directory_without_docker() {
    let directory = TempDir::new().unwrap();
    let config = test_config(directory.path(), 9);
    let source = directory.path().join("app.exe");
    fs::write(&source, "new").unwrap();
    fs::create_dir_all(config.shared_directory()).unwrap();
    fs::write(config.shared_directory().join("app.exe"), "old").unwrap();
    let docker = ScriptedDocker::default();
    missing_container(&docker);
    let vm = Dockur::with_runner(config.clone(), docker);

    let result = send_files::execute(
        SendFiles::try_from_paths(vec![source], ExistingDestinationPolicy::RefreshFiles).unwrap(),
        &vm,
    )
    .unwrap();

    assert_eq!(
        fs::read_to_string(config.shared_directory().join("app.exe")).unwrap(),
        "new"
    );
    assert_eq!(result.entries()[0].name().to_string(), "app.exe");
    assert_eq!(
        result.entries()[0].guest_destination().to_string(),
        "Desktop\\Shared\\app.exe"
    );
}

#[test]
fn send_requires_replace_policy_for_directories_then_replaces_them() {
    let directory = TempDir::new().unwrap();
    let config = test_config(directory.path(), 9);
    let source = directory.path().join("assets");
    fs::create_dir_all(source.join("icons")).unwrap();
    fs::write(source.join("icons/new.ico"), "new").unwrap();
    fs::create_dir_all(config.shared_directory().join("assets")).unwrap();
    fs::write(config.shared_directory().join("assets/old.txt"), "old").unwrap();
    let docker = ScriptedDocker::default();
    missing_container(&docker);
    missing_container(&docker);
    let vm = Dockur::with_runner(config.clone(), docker);

    let error = send_files::execute(
        SendFiles::try_from_paths(
            vec![source.clone()],
            ExistingDestinationPolicy::RefreshFiles,
        )
        .unwrap(),
        &vm,
    )
    .unwrap_err();

    assert!(matches!(error, SendFilesError::DestinationExists { .. }));

    send_files::execute(
        SendFiles::try_from_paths(vec![source], ExistingDestinationPolicy::Replace).unwrap(),
        &vm,
    )
    .unwrap();

    assert!(!config.shared_directory().join("assets/old.txt").exists());
    assert_eq!(
        fs::read_to_string(config.shared_directory().join("assets/icons/new.ico")).unwrap(),
        "new"
    );
}

#[test]
fn send_uses_the_live_container_shared_mount_when_available() {
    let directory = TempDir::new().unwrap();
    let configured = test_config(directory.path(), 9);
    let mounted = directory.path().join("mounted-shared");
    let inspection = format!(
        r#"[{{"State":{{"Status":"running","Running":true}},"Mounts":[{{"Source":"{}","Destination":"/shared"}}]}}]"#,
        mounted.display()
    );
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(0, &inspection, "")));
    let source = directory.path().join("app.exe");
    fs::write(&source, "binary").unwrap();
    let vm = Dockur::with_runner(configured.clone(), docker);

    send_files::execute(
        SendFiles::try_from_paths(vec![source], ExistingDestinationPolicy::RefreshFiles).unwrap(),
        &vm,
    )
    .unwrap();

    assert_eq!(
        fs::read_to_string(mounted.join("app.exe")).unwrap(),
        "binary"
    );
    assert!(!configured.shared_directory().join("app.exe").exists());
}

#[test]
fn release_test_resets_storage_stages_the_artifact_and_observes_success() {
    let directory = TempDir::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = test_config(directory.path(), listener.local_addr().unwrap().port());
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(0, running_inspection(), "")));
    docker.push(Ok(output(0, running_inspection(), "")));
    docker.push(Ok(output(0, "wvm-test\n", "")));
    docker.push(Ok(output(0, stopped_inspection(), "")));
    docker.push(Ok(output(0, "wvm-test\n", "")));
    docker.push(Ok(output(0, running_inspection(), "")));
    fs::create_dir_all(config.storage_directory()).unwrap();
    fs::write(config.storage_directory().join("dirty.txt"), "dirty").unwrap();
    fs::create_dir_all(config.golden_directory()).unwrap();
    fs::write(config.golden_directory().join("clean.txt"), "clean").unwrap();
    let artifact = directory.path().join("app.exe");
    fs::write(&artifact, "binary").unwrap();
    let result_directory = config.shared_directory().join(JOB_DIRECTORY);
    let watcher = thread::spawn({
        let result_directory = result_directory.clone();
        move || {
            for _ in 0..100 {
                if result_directory.join("job.cmd").exists() {
                    fs::write(result_directory.join("exit-code.txt"), "0").unwrap();
                    return;
                }
                thread::sleep(Duration::from_millis(10));
            }
            panic!("job.cmd was not staged");
        }
    });
    let vm = Dockur::with_runner(config.clone(), docker.clone());

    test_release::execute(TestRelease::try_new(artifact).unwrap(), &vm).unwrap();
    watcher.join().unwrap();

    assert!(!config.storage_directory().join("dirty.txt").exists());
    assert_eq!(
        fs::read_to_string(config.storage_directory().join("clean.txt")).unwrap(),
        "clean"
    );
    assert_eq!(
        fs::read_to_string(result_directory.join("artifact/app.exe")).unwrap(),
        "binary"
    );
    assert_eq!(docker.calls()[2], ["stop", "--time", "120", "wvm-test"]);
    assert_eq!(docker.calls()[4], ["start", "wvm-test"]);
}

#[test]
fn release_test_preserves_guest_failure_output() {
    let directory = TempDir::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = test_config(directory.path(), listener.local_addr().unwrap().port());
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(0, stopped_inspection(), "")));
    docker.push(Ok(output(0, stopped_inspection(), "")));
    docker.push(Ok(output(0, stopped_inspection(), "")));
    docker.push(Ok(output(0, "wvm-test\n", "")));
    docker.push(Ok(output(0, running_inspection(), "")));
    fs::create_dir_all(config.golden_directory()).unwrap();
    fs::write(config.golden_directory().join("clean.txt"), "clean").unwrap();
    let artifact = directory.path().join("app.exe");
    fs::write(&artifact, "binary").unwrap();
    let result_directory = config.shared_directory().join(JOB_DIRECTORY);
    let watcher = thread::spawn({
        let result_directory = result_directory.clone();
        move || {
            for _ in 0..100 {
                if result_directory.join("job.cmd").exists() {
                    fs::write(result_directory.join("stdout.txt"), "out").unwrap();
                    fs::write(result_directory.join("stderr.txt"), "boom").unwrap();
                    fs::write(result_directory.join("exit-code.txt"), "7").unwrap();
                    return;
                }
                thread::sleep(Duration::from_millis(10));
            }
            panic!("job.cmd was not staged");
        }
    });
    let vm = Dockur::with_runner(config, docker);

    let error = test_release::execute(TestRelease::try_new(artifact).unwrap(), &vm).unwrap_err();
    watcher.join().unwrap();

    assert!(error.to_string().contains("exit 7"));
    assert!(error.to_string().contains("stdout:\nout"));
    assert!(error.to_string().contains("stderr:\nboom"));
}
