use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};

pub(super) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("file has no parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .with_context(|| format!("replace {}", path.display()))?;
    Ok(())
}

pub(super) fn lock(home: &Path) -> Result<File> {
    fs::create_dir_all(home)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join("lock"))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                return Err(error).context(
                    "another winvm-rs command is changing this home; retry when it finishes",
                );
            }
        }
    }
}

pub(super) fn random_hex() -> Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")
        .context("VM management requires a local Linux host")?
        .read_exact(&mut bytes)?;
    Ok(hex(&bytes))
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(
        String::with_capacity(bytes.len() * 2),
        |mut output, byte| {
            let _ = write!(output, "{byte:02x}");
            output
        },
    )
}

pub(super) struct Output {
    pub(super) success: bool,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

pub(super) fn run(command: &mut Command, timeout: Duration) -> Result<Output> {
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()
        .with_context(|| format!("start {}", command.get_program().display()))?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!(
                "{} exceeded {}s; inspect the VM before retrying",
                command.get_program().display(),
                timeout.as_secs()
            );
        }
        thread::sleep(Duration::from_millis(25));
    };
    Ok(Output {
        success: status.success(),
        stdout: read_file(stdout)?,
        stderr: read_file(stderr)?,
    })
}

fn read_file(mut file: File) -> Result<String> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.take(4 * 1024 * 1024).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    reject_links(source)?;
    ensure!(
        !destination.exists(),
        "copy destination already exists: {}",
        destination.display()
    );
    let output = run(
        Command::new("cp")
            .args(["--reflink=auto", "--sparse=always", "-R", "--"])
            .arg(source)
            .arg(destination),
        Duration::from_secs(3600),
    )?;
    ensure!(
        output.success,
        "copy {}: {}",
        source.display(),
        output.stderr.trim()
    );
    Ok(())
}

fn reject_links(path: &Path) -> Result<()> {
    let metadata = path.symlink_metadata()?;
    ensure!(
        metadata.is_file() || metadata.is_dir(),
        "only regular files and directories can be copied: {}",
        path.display()
    );
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            reject_links(&entry?.path())?;
        }
    }
    Ok(())
}

pub(super) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let file = File::open(path).with_context(|| format!("read {}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 1024 * 1024,
        "oversized protocol file: {}",
        path.display()
    );
    serde_json::from_slice(&bytes).with_context(|| format!("decode {}", path.display()))
}

pub(super) fn replace_path(source: &Path, destination: &Path) -> Result<()> {
    let parent = destination.parent().context("destination has no parent")?;
    let backup = tempfile::Builder::new()
        .prefix(".replaced-")
        .tempdir_in(parent)?;
    let old = backup.path().join("previous");
    fs::rename(destination, &old)?;
    if let Err(error) = fs::rename(source, destination) {
        if let Err(restore) = fs::rename(&old, destination) {
            let recovery = backup.keep();
            anyhow::bail!(
                "replace failed: {error}; rollback failed: {restore}; original contents are preserved at {}",
                recovery.join("previous").display()
            );
        }
        return Err(error).context("replace path; original contents restored");
    }
    backup
        .close()
        .context("path replaced, but removing its previous contents failed")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_replacement_restores_the_original_directory() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("state");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("disk"), "original").unwrap();
        assert!(replace_path(&root.path().join("missing"), &destination).is_err());
        assert_eq!(
            fs::read_to_string(destination.join("disk")).unwrap(),
            "original"
        );
    }

    #[test]
    fn replacement_handles_downloaded_files_and_state_directories() {
        for directory in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let source = root.path().join("source");
            let destination = root.path().join("destination");
            let (source_content, destination_content) = if directory {
                fs::create_dir(&source).unwrap();
                fs::create_dir(&destination).unwrap();
                (source.join("content"), destination.join("content"))
            } else {
                (source.clone(), destination.clone())
            };
            fs::write(source_content, "new").unwrap();
            fs::write(&destination_content, "old").unwrap();
            replace_path(&source, &destination).unwrap();
            assert_eq!(fs::read_to_string(destination_content).unwrap(), "new");
            assert!(!source.exists());
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn copies_reject_symlinks_instead_of_reading_outside_the_source() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        fs::create_dir(&source).unwrap();
        std::os::unix::fs::symlink("/etc", source.join("outside")).unwrap();
        assert!(copy_tree(&source, &root.path().join("copy")).is_err());
        assert!(!root.path().join("copy").exists());
    }
}
