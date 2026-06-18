use std::{fs, path::Path};

use crate::provider::ProviderError;

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ProviderError> {
    fs::write(path, bytes)
        .map_err(|err| ProviderError::Backend(format!("failed to write {}: {err}", path.display())))
}

pub(super) fn copy_dir(from: &Path, to: &Path) -> Result<(), ProviderError> {
    if !from.is_dir() {
        return Err(ProviderError::Backend(format!(
            "{} is not a directory",
            from.display()
        )));
    }
    fs::create_dir_all(to).map_err(|err| {
        ProviderError::Backend(format!("failed to create {}: {err}", to.display()))
    })?;
    for entry in fs::read_dir(from).map_err(|err| {
        ProviderError::Backend(format!("failed to read {}: {err}", from.display()))
    })? {
        let entry = entry.map_err(|err| {
            ProviderError::Backend(format!("failed to read {} entry: {err}", from.display()))
        })?;
        let source = entry.path();
        let dest = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir(&source, &dest)?;
        } else {
            fs::copy(&source, &dest).map_err(|err| {
                ProviderError::Backend(format!(
                    "failed to copy {} to {}: {err}",
                    source.display(),
                    dest.display()
                ))
            })?;
        }
    }
    Ok(())
}

pub(super) fn remove_destination(path: &Path) -> Result<(), ProviderError> {
    let metadata = fs::symlink_metadata(path).map_err(|err| {
        ProviderError::Transfer(format!("failed to read {}: {err}", path.display()))
    })?;
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path).map_err(|err| {
            ProviderError::Transfer(format!("failed to remove {}: {err}", path.display()))
        })
    } else {
        fs::remove_file(path).map_err(|err| {
            ProviderError::Transfer(format!("failed to remove {}: {err}", path.display()))
        })
    }
}

pub(super) fn copy_regular_dir(from: &Path, to: &Path) -> Result<(), ProviderError> {
    fs::create_dir_all(to).map_err(|err| {
        ProviderError::Transfer(format!("failed to create {}: {err}", to.display()))
    })?;
    for entry in fs::read_dir(from).map_err(|err| {
        ProviderError::Transfer(format!("failed to read {}: {err}", from.display()))
    })? {
        let entry = entry.map_err(|err| {
            ProviderError::Transfer(format!("failed to read {} entry: {err}", from.display()))
        })?;
        let source = entry.path();
        let dest = to.join(entry.file_name());
        let file_type = entry.file_type().map_err(|err| {
            ProviderError::Transfer(format!("failed to read {} type: {err}", source.display()))
        })?;
        if file_type.is_dir() {
            copy_regular_dir(&source, &dest)?;
        } else if file_type.is_file() {
            fs::copy(&source, &dest).map_err(|err| {
                ProviderError::Transfer(format!(
                    "failed to copy {} to {}: {err}",
                    source.display(),
                    dest.display()
                ))
            })?;
        } else {
            return Err(ProviderError::SendSourceUnsupported(source));
        }
    }
    Ok(())
}
