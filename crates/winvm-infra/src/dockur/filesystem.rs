use std::{fs, io, path::Path};

use winvm_application::vm::vm_client::VmClientError;

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), VmClientError> {
    fs::write(path, bytes).map_err(|source| VmClientError::FileSystem {
        action: "write",
        path: path.to_path_buf(),
        source,
    })
}

pub(super) fn copy_directory(source: &Path, destination: &Path) -> Result<(), VmClientError> {
    if !source.is_dir() {
        return Err(VmClientError::FileSystem {
            action: "read directory",
            path: source.to_path_buf(),
            source: io::Error::new(io::ErrorKind::InvalidInput, "path is not a directory"),
        });
    }
    fs::create_dir_all(destination).map_err(|source| VmClientError::FileSystem {
        action: "create",
        path: destination.to_path_buf(),
        source,
    })?;
    for entry in fs::read_dir(source).map_err(|error| VmClientError::FileSystem {
        action: "read",
        path: source.to_path_buf(),
        source: error,
    })? {
        let entry = entry.map_err(|error| VmClientError::FileSystem {
            action: "read entry in",
            path: source.to_path_buf(),
            source: error,
        })?;
        let entry_source = entry.path();
        let entry_destination = destination.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|source| VmClientError::FileSystem {
                action: "read type of",
                path: entry_source.clone(),
                source,
            })?;
        if file_type.is_dir() {
            copy_directory(&entry_source, &entry_destination)?;
        } else if file_type.is_file() {
            fs::copy(&entry_source, &entry_destination).map_err(|source| {
                VmClientError::FileSystem {
                    action: "copy",
                    path: entry_source,
                    source,
                }
            })?;
        } else {
            return Err(VmClientError::FileSystem {
                action: "copy",
                path: entry_source,
                source: io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "path is not a regular file or directory",
                ),
            });
        }
    }
    Ok(())
}
