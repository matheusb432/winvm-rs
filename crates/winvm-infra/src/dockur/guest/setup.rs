use std::{fs, path::Path};

use anyhow::Result;
use sha2::{Digest, Sha256};

use super::Dockur;
use crate::dockur::filesystem::{atomic_write, hex, lock, random_hex};

const AGENT: &str = include_str!("../../../guest/Agent.cs");
const INSTALL: &str = include_str!("../../../guest/install.cmd");

impl Dockur {
    pub(in crate::dockur) fn stage_guest_setup(&self) -> Result<String> {
        let _lock = lock(&self.config.home)?;
        let root = self.state_path(&self.current()?);
        let version = &hex(&Sha256::digest(AGENT.as_bytes()))[..16];
        let setup = root.join(format!("shared/.winvm/setup-{version}"));
        Self::write_setup(&setup, &root)?;
        Ok(format!(
            r"\\host.lan\Data\.winvm\setup-{version}\install.cmd"
        ))
    }

    pub(in crate::dockur) fn prepare_boot(&self) -> Result<()> {
        let root = self.state_path(&self.current()?);
        Self::write_setup(&root.join("oem"), &root)?;
        // Dockur invokes install.bat after Windows setup, before its first normal boot.
        atomic_write(
            &root.join("oem/install.bat"),
            b"@echo off\r\ncall \"%~dp0install.cmd\"\r\n",
        )?;
        let control = root.join("shared/.winvm");
        fs::create_dir_all(control.join("jobs"))?;
        atomic_write(&control.join("session"), random_hex()?.as_bytes())
    }

    fn write_setup(path: &Path, root: &Path) -> Result<()> {
        fs::create_dir_all(path)?;
        atomic_write(&path.join("Agent.cs"), AGENT.as_bytes())?;
        atomic_write(
            &path.join("install.cmd"),
            INSTALL.replace('\n', "\r\n").as_bytes(),
        )?;
        atomic_write(&path.join("key"), &fs::read(root.join("key"))?)
    }
}
