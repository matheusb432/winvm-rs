use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::Path,
};

use anyhow::{Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use winvm_application::guest::{
    JobId,
    request::{GuestAction, GuestRequest},
};

use super::Dockur;
use crate::dockur::filesystem::{copy_tree, hex, lock, replace_path};

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum TransferManifest {
    Directory { children: BTreeMap<String, Self> },
    File { sha256: String },
}

pub(super) fn stage_upload(
    home: &Path,
    directory: &Path,
    source: &Path,
) -> Result<TransferManifest> {
    let staging = tempfile::tempdir_in(home)?;
    let staged = staging.path().join("payload");
    copy_tree(source, &staged)?;
    let manifest = transfer_manifest(&staged, &mut 10_000, 0)?;
    fs::rename(staged, directory.join("payload"))?;
    Ok(manifest)
}

impl Dockur {
    pub(in crate::dockur) fn collect_transfer(
        &self,
        id: &JobId,
        request: &GuestRequest,
    ) -> Result<()> {
        let _lock = lock(&self.config.home)?;
        let (destination, replace) = match request.action() {
            GuestAction::Get {
                destination,
                replace,
                ..
            } => (destination, *replace),
            GuestAction::Screenshot { destination } => (destination, false),
            _ => return Ok(()),
        };
        ensure!(
            replace || !destination.exists(),
            "destination already exists: {}",
            destination.display()
        );
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let staging = tempfile::tempdir_in(parent)?;
        let staged = staging.path().join("payload");
        copy_tree(
            &self
                .control()?
                .join("jobs")
                .join(id.as_ref())
                .join("payload"),
            &staged,
        )?;
        if destination.exists() {
            replace_path(&staged, destination)?;
        } else {
            fs::rename(staged, destination)?;
        }
        Ok(())
    }
}

fn transfer_manifest(path: &Path, remaining: &mut usize, depth: usize) -> Result<TransferManifest> {
    ensure!(
        *remaining > 0 && depth <= 32,
        "transfers support at most 10000 entries and 32 directory levels"
    );
    *remaining -= 1;
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        let mut children = BTreeMap::new();
        for child in fs::read_dir(path)? {
            let child = child?;
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("transfer names must use UTF-8"))?;
            ensure!(
                !name.contains(['\\', ':']),
                "transfer name is not a Windows filename: {name}"
            );
            children.insert(
                name,
                transfer_manifest(&child.path(), remaining, depth + 1)?,
            );
        }
        return Ok(TransferManifest::Directory { children });
    }
    ensure!(
        metadata.is_file(),
        "transfers require regular files or directories"
    );
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(TransferManifest::File {
        sha256: hex(&hash.finalize()),
    })
}
