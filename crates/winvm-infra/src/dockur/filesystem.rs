use std::{
    fs, io,
    path::{Path, PathBuf},
};

use winvm_application::vm::ExternalError;

pub(super) enum CopyDirectoryError {
    FileSystem {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    Unsupported {
        path: PathBuf,
    },
}

impl CopyDirectoryError {
    pub(super) fn into_external(self) -> ExternalError {
        match self {
            Self::FileSystem {
                action,
                path,
                source,
            } => ExternalError::FileSystem {
                action,
                path,
                source,
            },
            Self::Unsupported { path } => ExternalError::FileSystem {
                action: "copy",
                path,
                source: io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "path is not a regular file or directory",
                ),
            },
        }
    }
}

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ExternalError> {
    fs::write(path, bytes).map_err(|source| ExternalError::FileSystem {
        action: "write",
        path: path.to_path_buf(),
        source,
    })
}

pub(super) fn copy_directory(source: &Path, destination: &Path) -> Result<(), CopyDirectoryError> {
    if !source.is_dir() {
        return Err(CopyDirectoryError::FileSystem {
            action: "read directory",
            path: source.to_path_buf(),
            source: io::Error::new(io::ErrorKind::InvalidInput, "path is not a directory"),
        });
    }
    fs::create_dir_all(destination).map_err(|source| CopyDirectoryError::FileSystem {
        action: "create",
        path: destination.to_path_buf(),
        source,
    })?;
    for entry in fs::read_dir(source).map_err(|error| CopyDirectoryError::FileSystem {
        action: "read",
        path: source.to_path_buf(),
        source: error,
    })? {
        let entry = entry.map_err(|error| CopyDirectoryError::FileSystem {
            action: "read entry in",
            path: source.to_path_buf(),
            source: error,
        })?;
        let entry_source = entry.path();
        let entry_destination = destination.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|source| CopyDirectoryError::FileSystem {
                action: "read type of",
                path: entry_source.clone(),
                source,
            })?;
        if file_type.is_dir() {
            copy_directory(&entry_source, &entry_destination)?;
        } else if file_type.is_file() {
            fs::copy(&entry_source, &entry_destination).map_err(|source| {
                CopyDirectoryError::FileSystem {
                    action: "copy",
                    path: entry_source,
                    source,
                }
            })?;
        } else {
            return Err(CopyDirectoryError::Unsupported { path: entry_source });
        }
    }
    Ok(())
}

pub(super) fn remove_path(path: &Path) -> Result<(), ExternalError> {
    let metadata = fs::symlink_metadata(path).map_err(|source| ExternalError::FileSystem {
        action: "read",
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path).map_err(|source| ExternalError::FileSystem {
            action: "remove",
            path: path.to_path_buf(),
            source,
        })
    } else {
        fs::remove_file(path).map_err(|source| ExternalError::FileSystem {
            action: "remove",
            path: path.to_path_buf(),
            source,
        })
    }
}
