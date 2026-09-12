use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use winvm_application::vm::{
    Error, StateInfo, StateName,
    manage_states::{ChangeState, StateSource, StateStore},
};

use super::{
    Dockur, backend_error,
    filesystem::{atomic_write, copy_tree, lock, random_hex},
};

impl Dockur {
    pub fn states(&self) -> Result<Vec<StateInfo>> {
        let selected = self.selected()?;
        let root = self.config.home.join("states");
        if !root.exists() {
            return Ok(Vec::new());
        }
        let mut states = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let Ok(name) = StateName::try_new(entry.file_name().to_string_lossy().into_owned())
            else {
                continue;
            };
            ensure!(
                entry.file_type()?.is_dir(),
                "state directory is not a regular directory: {}",
                entry.path().display()
            );
            let storage = entry.path().join("storage");
            states.push(StateInfo {
                selected: selected.as_ref() == Some(&name),
                name,
                installed: storage.join("windows.ver").is_file(),
                storage,
            });
        }
        states.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(states)
    }

    pub(super) fn selected(&self) -> Result<Option<StateName>> {
        match fs::read_to_string(self.config.home.join("selected")) {
            Ok(name) => Ok(Some(
                StateName::try_new(name.trim().to_owned()).context("invalid selected state")?,
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn current(&self) -> Result<StateName> {
        let state = self
            .selected()?
            .context("no state selected; run `state create default`, then `up`")?;
        self.require_state(&state)?;
        Ok(state)
    }

    pub(super) fn state_path(&self, state: &StateName) -> PathBuf {
        self.config.home.join("states").join(state.as_ref())
    }

    fn require_state(&self, state: &StateName) -> Result<PathBuf> {
        let path = self.state_path(state);
        let metadata = path
            .symlink_metadata()
            .with_context(|| format!("state {state} does not exist"))?;
        ensure!(
            metadata.is_dir(),
            "state {state} is not a regular directory"
        );
        Ok(path)
    }

    fn change_state(&self, change: ChangeState) -> Result<()> {
        let _lock = lock(&self.config.home)?;
        fs::create_dir_all(self.config.home.join("states"))?;
        match change {
            ChangeState::Create { name, source } => {
                ensure!(
                    !self.state_path(&name).exists(),
                    "state {name} already exists"
                );
                let staged = self.stage_state(&source)?;
                fs::rename(staged.path(), self.state_path(&name))?;
                if self.selected()?.is_none() {
                    self.select(&name)?;
                }
            }
            ChangeState::Use(name) => {
                self.require_state(&name)?;
                self.detach_container()?;
                self.select(&name)?;
            }
            ChangeState::Reset { name, source } => {
                let destination = self.require_state(&name)?;
                self.require_stopped()?;
                Self::require_unmounted(&destination)?;
                let staged = self.stage_state(&source)?;
                self.detach_container()?;
                replace_directory(staged.path(), &destination)?;
            }
            ChangeState::Remove(name) => {
                let path = self.require_state(&name)?;
                self.require_stopped()?;
                ensure!(
                    self.selected()?.as_ref() != Some(&name),
                    "select another state before removing {name}"
                );
                Self::require_unmounted(&path)?;
                fs::remove_dir_all(path)?;
            }
        }
        Ok(())
    }

    fn select(&self, name: &StateName) -> Result<()> {
        atomic_write(&self.config.home.join("selected"), name.as_ref().as_bytes())
    }

    fn stage_state(&self, source: &StateSource) -> Result<tempfile::TempDir> {
        let stage = tempfile::Builder::new()
            .prefix(".staging-")
            .tempdir_in(self.config.home.join("states"))?;
        match source {
            StateSource::Fresh => {
                fs::create_dir(stage.path().join("storage"))?;
            }
            StateSource::Clone(source) => {
                self.require_stopped()?;
                let root = self.require_state(source)?;
                Self::require_unmounted(&root)?;
                copy_tree(&root.join("storage"), &stage.path().join("storage"))?;
                fs::copy(root.join("key"), stage.path().join("key"))?;
            }
            StateSource::Import(storage) => {
                self.require_stopped()?;
                let storage = storage
                    .canonicalize()
                    .context("import storage directory does not exist")?;
                ensure!(
                    storage.join("windows.ver").is_file() && storage.join("data.img").is_file(),
                    "import must point to a complete Dockur /storage directory containing windows.ver and data.img"
                );
                Self::require_unmounted(&storage)?;
                copy_tree(&storage, &stage.path().join("storage"))?;
            }
        }
        if !stage.path().join("key").exists() {
            atomic_write(&stage.path().join("key"), random_hex()?.as_bytes())?;
        }
        for directory in ["oem", "shared"] {
            fs::create_dir(stage.path().join(directory))?;
        }
        Ok(stage)
    }
}

impl StateStore for Dockur {
    fn change(&self, change: ChangeState) -> Result<(), Error> {
        self.change_state(change).map_err(backend_error)
    }
}

pub(super) fn replace_directory(source: &Path, destination: &Path) -> Result<()> {
    let parent = destination.parent().context("destination has no parent")?;
    let backup = tempfile::Builder::new()
        .prefix(".replaced-")
        .tempdir_in(parent)?;
    let old = backup.path().join("state");
    fs::rename(destination, &old)?;
    if let Err(error) = fs::rename(source, destination) {
        if let Err(restore) = fs::rename(&old, destination) {
            let recovery = backup.keep();
            anyhow::bail!(
                "replace failed: {error}; rollback failed: {restore}; original state is preserved at {}",
                recovery.join("state").display()
            );
        }
        return Err(error).context("replace state; original state restored");
    }
    backup
        .close()
        .context("state replaced, but removing its old disk failed")?;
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
        assert!(replace_directory(&root.path().join("missing"), &destination).is_err());
        assert_eq!(
            fs::read_to_string(destination.join("disk")).unwrap(),
            "original"
        );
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
