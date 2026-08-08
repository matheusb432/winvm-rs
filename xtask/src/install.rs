use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use crate::release;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InstallAction {
    Installed,
    Updated,
    Unchanged,
}

impl InstallAction {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Updated => "updated",
            Self::Unchanged => "unchanged",
        }
    }
}

pub(super) fn install() -> Result<()> {
    println!("Building release binary...");
    release::build()?;
    let src = release::binary_path()?;
    let dst = install_path()?;
    let action = install_cli_binary(&src, &dst)?;
    println!("winvm-rs {} -> {}", action.as_str(), dst.display());
    Ok(())
}

pub(super) fn uninstall(remove_config: bool, force: bool) -> Result<()> {
    let dst = install_path()?;
    if dst.exists() {
        fs::remove_file(&dst).with_context(|| format!("failed to remove {}", dst.display()))?;
        println!("removed {}", dst.display());
    } else {
        println!("nothing to remove at {}", dst.display());
    }

    if remove_config {
        for name in ["winvm-rs.toml", "winvm-rs.secrets.toml"] {
            remove_cli_config(&env::current_dir()?.join(name), force)?;
        }
    }

    Ok(())
}

fn install_path() -> Result<PathBuf> {
    let bindir = match env::var_os("WINVM_RS_BINDIR") {
        Some(path) => PathBuf::from(path),
        None => home_dir()?.join(".local").join("bin"),
    };
    Ok(bindir.join(release::binary_name()))
}

fn home_dir() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .context("HOME is not set; set WINVM_RS_BINDIR to choose an install directory")
}

fn install_cli_binary(src: &Path, dst: &Path) -> Result<InstallAction> {
    release::ensure_parent_directory(dst)?;
    copy_if_changed(src, dst)
}

fn copy_if_changed(src: &Path, dst: &Path) -> Result<InstallAction> {
    if dst.exists() {
        if fs::read(src).with_context(|| format!("failed to read {}", src.display()))?
            == fs::read(dst).with_context(|| format!("failed to read {}", dst.display()))?
        {
            return Ok(InstallAction::Unchanged);
        }
        fs::copy(src, dst)
            .with_context(|| format!("failed to copy {} to {}", src.display(), dst.display()))?;
        return Ok(InstallAction::Updated);
    }

    fs::copy(src, dst)
        .with_context(|| format!("failed to copy {} to {}", src.display(), dst.display()))?;
    Ok(InstallAction::Installed)
}

fn remove_cli_config(path: &Path, force: bool) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }

    if !force {
        if !io::stdin().is_terminal() {
            eprintln!(
                "Delete config file '{}'? [refused: non-interactive, pass --force to proceed]",
                path.display()
            );
            return Ok(());
        }
        eprint!("Delete config file '{}'? [y/N] ", path.display());
        io::stderr().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        match answer.trim() {
            "y" | "Y" | "yes" | "Yes" => {}
            _ => return Ok(()),
        }
    }

    fs::remove_file(path).with_context(|| format!("failed to remove {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let unique = format!(
            "winvm-rs-xtask-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        env::temp_dir().join(unique)
    }

    #[test]
    fn copy_if_changed_reports_installed_updated_and_unchanged() {
        let dir = temp_path("copy");
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src");
        let dst = dir.join("bin").join("winvm-rs");
        fs::write(&src, "v1").unwrap();

        assert_eq!(
            install_cli_binary(&src, &dst).unwrap(),
            InstallAction::Installed
        );
        assert_eq!(
            install_cli_binary(&src, &dst).unwrap(),
            InstallAction::Unchanged
        );

        fs::write(&src, "v2").unwrap();
        assert_eq!(
            install_cli_binary(&src, &dst).unwrap(),
            InstallAction::Updated
        );
        assert_eq!(fs::read_to_string(&dst).unwrap(), "v2");

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn noninteractive_config_removal_without_force_keeps_file() {
        let dir = temp_path("config");
        fs::create_dir_all(&dir).unwrap();
        let config = dir.join("winvm-rs.toml");
        fs::write(&config, "version = \"11l\"").unwrap();

        remove_cli_config(&config, false).unwrap();

        assert!(config.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn forced_config_removal_deletes_file() {
        let dir = temp_path("forced-config");
        fs::create_dir_all(&dir).unwrap();
        let config = dir.join("winvm-rs.toml");
        fs::write(&config, "version = \"11l\"").unwrap();

        remove_cli_config(&config, true).unwrap();

        assert!(!config.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
