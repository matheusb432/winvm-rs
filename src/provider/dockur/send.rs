use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    Dockur,
    host_fs::{copy_regular_dir, remove_destination},
};
use crate::provider::{
    GuestRoot, ProviderError, SendReport, SendRequest, SentEntry, send as send_core,
    send::TransferName,
};

impl Dockur {
    pub(super) fn send_report(&self, request: SendRequest) -> Result<SendReport, ProviderError> {
        let sources = send_core::select_sources(&request.paths, || {
            default_sources(Path::new(SendRequest::DEFAULT_SOURCE_DIR))
        })?;
        let shared_dir = self
            .container_shared_dir()
            .unwrap_or_else(|| self.config.shared_dir.clone());
        let entries = sources
            .iter()
            .map(|path| self.copy_send_source(&shared_dir, path, request.force))
            .collect::<Result<Vec<_>, _>>()?;
        let guest_root = GuestRoot::try_new("\\\\host.lan\\Data".to_owned())
            .map_err(|err| ProviderError::Transfer(format!("invalid guest root literal: {err}")))?;
        Ok(SendReport {
            entries,
            guest_root,
        })
    }

    fn copy_send_source(
        &self,
        shared_dir: &Path,
        source: &Path,
        force: bool,
    ) -> Result<SentEntry, ProviderError> {
        let metadata = fs::symlink_metadata(source).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                ProviderError::SendSourceNotFound(source.to_path_buf())
            } else {
                ProviderError::Transfer(format!("failed to read {}: {err}", source.display()))
            }
        })?;
        let file_type = metadata.file_type();
        if !file_type.is_file() && !file_type.is_dir() {
            return Err(ProviderError::SendSourceUnsupported(source.to_path_buf()));
        }

        let name = TransferName::from_source_path(source)?;
        let dest = shared_dir.join(name.to_string());
        fs::create_dir_all(shared_dir).map_err(|err| {
            ProviderError::Transfer(format!("failed to create {}: {err}", shared_dir.display()))
        })?;
        if let Some(dest_type) = existing_destination_type(&dest)? {
            let can_refresh_file = file_type.is_file() && dest_type.is_file();
            if !can_refresh_file {
                if !force {
                    return Err(ProviderError::SendDestinationExists(dest));
                }
                remove_destination(&dest)?;
            } else if force {
                remove_destination(&dest)?;
            }
        }

        if file_type.is_dir() {
            copy_regular_dir(source, &dest)?;
        } else {
            fs::copy(source, &dest).map_err(|err| {
                ProviderError::Transfer(format!(
                    "failed to copy {} to {}: {err}",
                    source.display(),
                    dest.display()
                ))
            })?;
        }
        SentEntry::for_shared_root(source.to_path_buf(), dest, name)
    }
}

fn existing_destination_type(path: &Path) -> Result<Option<fs::FileType>, ProviderError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(ProviderError::Transfer(format!(
            "failed to read {}: {err}",
            path.display()
        ))),
    }
}

pub(super) fn default_sources(default_dir: &Path) -> Result<Vec<PathBuf>, ProviderError> {
    let metadata = fs::symlink_metadata(default_dir).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            ProviderError::SendDefaultSourceNotFound(default_dir.to_path_buf())
        } else {
            ProviderError::Transfer(format!("failed to read {}: {err}", default_dir.display()))
        }
    })?;
    if !metadata.file_type().is_dir() {
        return Err(ProviderError::SendSourceUnsupported(
            default_dir.to_path_buf(),
        ));
    }

    let mut sources = fs::read_dir(default_dir)
        .map_err(|err| {
            ProviderError::Transfer(format!("failed to read {}: {err}", default_dir.display()))
        })?
        .map(|entry| {
            entry.map(|entry| entry.path()).map_err(|err| {
                ProviderError::Transfer(format!(
                    "failed to read {} entry: {err}",
                    default_dir.display()
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    sources.sort();
    if sources.is_empty() {
        return Err(ProviderError::SendDefaultSourceEmpty(
            default_dir.to_path_buf(),
        ));
    }
    Ok(sources)
}
