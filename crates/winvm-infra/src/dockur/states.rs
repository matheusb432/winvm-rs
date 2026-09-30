use std::{fs, path::PathBuf};

use anyhow::{Context, Result, ensure};
use winvm_application::{
    error::Error,
    states::{
        StateInfo, StateName, StateStore,
        change_state::{ChangeState, StateSource},
    },
};

use super::{
    Dockur, backend_error,
    filesystem::{atomic_write, copy_tree, lock, random_hex, replace_path},
};

impl Dockur {
    fn list_states(&self) -> Result<Vec<StateInfo>> {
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
                replace_path(staged.path(), &destination)?;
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
    fn states(&self) -> Result<Vec<StateInfo>, Error> {
        self.list_states().map_err(backend_error)
    }
    fn change(&self, change: ChangeState) -> Result<(), Error> {
        self.change_state(change).map_err(backend_error)
    }
}
