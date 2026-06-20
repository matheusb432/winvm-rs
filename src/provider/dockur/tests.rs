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
use crate::provider::dockur::docker::{CommandOutput, DockerRunner};
use crate::provider::dockur::send::default_sources as default_send_sources;
use crate::provider::{SendRequest, WinVersion};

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

fn inspect_with_shared_mount(shared: &Path) -> String {
    format!(
        r#"[{{"State":{{"Status":"running","Running":true}},"Mounts":[{{"Source":"{}","Destination":"/shared"}}]}}]"#,
        shared.display()
    )
}

fn push_missing_container(docker: &ScriptedDocker) {
    docker.push(Ok(output(1, "", "No such object: wvm-test")));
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
fn send_copies_files_to_configured_shared_root_when_no_container_exists() {
    let root = temp_root();
    let cfg = config(root.clone());
    let docker = ScriptedDocker::default();
    push_missing_container(&docker);
    let source = root.join("app.exe");
    fs::write(&source, "binary").unwrap();

    let report = Dockur::with_runner(cfg.clone(), docker.clone())
        .send(SendRequest {
            force: false,
            paths: vec![source],
        })
        .unwrap();

    assert_eq!(
        fs::read_to_string(cfg.shared_dir.join("app.exe")).unwrap(),
        "binary"
    );
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].name.to_string(), "app.exe");
    assert_eq!(report.entries[0].source, root.join("app.exe"));
    assert_eq!(report.entries[0].host_dest, cfg.shared_dir.join("app.exe"));
    assert_eq!(
        report.entries[0].guest_dest.to_string(),
        "Desktop\\Shared\\app.exe"
    );
    assert_eq!(report.guest_root.to_string(), "\\\\host.lan\\Data");
    assert_eq!(
        docker.calls()[0],
        ["inspect", "--type", "container", "wvm-test"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_uses_existing_container_shared_mount_over_configured_shared_dir() {
    let root = temp_root();
    let cfg = config(root.clone());
    let mounted_shared = root.join("mounted-shared");
    let docker = ScriptedDocker::default();
    docker.push(Ok(output(
        0,
        &inspect_with_shared_mount(&mounted_shared),
        "",
    )));
    let source = root.join("app.exe");
    fs::write(&source, "binary").unwrap();

    let report = Dockur::with_runner(cfg.clone(), docker.clone())
        .send(SendRequest {
            force: false,
            paths: vec![source],
        })
        .unwrap();

    assert!(!cfg.shared_dir.join("app.exe").exists());
    assert_eq!(
        fs::read_to_string(mounted_shared.join("app.exe")).unwrap(),
        "binary"
    );
    assert_eq!(report.entries[0].host_dest, mounted_shared.join("app.exe"));
    assert_eq!(
        docker.calls()[0],
        ["inspect", "--type", "container", "wvm-test"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn default_send_sources_reads_shared_vm_contents() {
    let root = temp_root();
    let default_dir = root.join(SendRequest::DEFAULT_SOURCE_DIR);
    fs::create_dir_all(default_dir.join("assets")).unwrap();
    fs::write(default_dir.join("hello.txt"), "hello").unwrap();

    let sources = default_send_sources(&default_dir).unwrap();

    assert_eq!(
        sources,
        [default_dir.join("assets"), default_dir.join("hello.txt")]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn default_send_sources_fail_when_shared_vm_folder_is_missing_or_empty() {
    let root = temp_root();
    let default_dir = root.join(SendRequest::DEFAULT_SOURCE_DIR);

    let missing = default_send_sources(&default_dir).unwrap_err();
    assert!(matches!(
        missing,
        ProviderError::SendDefaultSourceNotFound(_)
    ));

    fs::create_dir_all(&default_dir).unwrap();
    let empty = default_send_sources(&default_dir).unwrap_err();
    assert!(matches!(empty, ProviderError::SendDefaultSourceEmpty(_)));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_copies_directories_recursively_to_shared_root() {
    let root = temp_root();
    let cfg = config(root.clone());
    let docker = ScriptedDocker::default();
    push_missing_container(&docker);
    let source = root.join("assets");
    fs::create_dir_all(source.join("icons")).unwrap();
    fs::write(source.join("icons/app.ico"), "icon").unwrap();

    let report = Dockur::with_runner(cfg.clone(), docker.clone())
        .send(SendRequest {
            force: false,
            paths: vec![source],
        })
        .unwrap();

    assert_eq!(
        fs::read_to_string(cfg.shared_dir.join("assets/icons/app.ico")).unwrap(),
        "icon"
    );
    assert_eq!(report.entries[0].name.to_string(), "assets");
    assert_eq!(report.entries[0].source, root.join("assets"));
    assert_eq!(report.entries[0].host_dest, cfg.shared_dir.join("assets"));
    assert_eq!(
        report.entries[0].guest_dest.to_string(),
        "Desktop\\Shared\\assets"
    );
    assert_eq!(
        docker.calls()[0],
        ["inspect", "--type", "container", "wvm-test"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_replaces_existing_file_destination_without_force() {
    let root = temp_root();
    let cfg = config(root.clone());
    let docker = ScriptedDocker::default();
    push_missing_container(&docker);
    let source = root.join("app.exe");
    fs::write(&source, "new").unwrap();
    fs::create_dir_all(&cfg.shared_dir).unwrap();
    fs::write(cfg.shared_dir.join("app.exe"), "old").unwrap();

    Dockur::with_runner(cfg.clone(), docker)
        .send(SendRequest {
            force: false,
            paths: vec![source],
        })
        .unwrap();

    assert_eq!(
        fs::read_to_string(cfg.shared_dir.join("app.exe")).unwrap(),
        "new"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_still_requires_force_to_replace_existing_destination_directories() {
    let root = temp_root();
    let cfg = config(root.clone());
    let docker = ScriptedDocker::default();
    push_missing_container(&docker);
    let source = root.join("assets");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("new.txt"), "new").unwrap();
    fs::create_dir_all(cfg.shared_dir.join("assets")).unwrap();
    fs::write(cfg.shared_dir.join("assets/old.txt"), "old").unwrap();

    let err = Dockur::with_runner(cfg.clone(), docker)
        .send(SendRequest {
            force: false,
            paths: vec![source],
        })
        .unwrap_err();

    assert!(err.to_string().contains("destination already exists"));
    assert_eq!(
        fs::read_to_string(cfg.shared_dir.join("assets/old.txt")).unwrap(),
        "old"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_force_replaces_existing_destination_directories() {
    let root = temp_root();
    let cfg = config(root.clone());
    let docker = ScriptedDocker::default();
    push_missing_container(&docker);
    let source = root.join("assets");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("new.txt"), "new").unwrap();
    fs::create_dir_all(cfg.shared_dir.join("assets")).unwrap();
    fs::write(cfg.shared_dir.join("assets/old.txt"), "old").unwrap();

    Dockur::with_runner(cfg.clone(), docker)
        .send(SendRequest {
            force: true,
            paths: vec![source],
        })
        .unwrap();

    assert!(!cfg.shared_dir.join("assets/old.txt").exists());
    assert_eq!(
        fs::read_to_string(cfg.shared_dir.join("assets/new.txt")).unwrap(),
        "new"
    );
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
