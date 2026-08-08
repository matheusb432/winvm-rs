use std::{
    fs, io,
    path::{Path, PathBuf},
};

use winvm_application::vm::{
    ExternalError,
    send_files::{
        ExistingDestinationPolicy, SendFiles, SendFilesError, SendFilesOk, SendSourcePath,
        SentEntry,
    },
};

use super::{
    Dockur,
    filesystem::{CopyDirectoryError, copy_directory, remove_path},
};

impl Dockur {
    pub(super) fn send_files_to_shared_directory(
        &self,
        request: SendFiles,
    ) -> Result<SendFilesOk, SendFilesError> {
        let (explicit_sources, destination_policy) = request.into_parts();
        let sources = match explicit_sources {
            Some(sources) => sources,
            None => default_sources(Path::new(SendFiles::DEFAULT_SOURCE_DIRECTORY))?,
        };
        // Sending remains available offline when Docker discovery fails.
        let shared_directory = self
            .discover_container_shared_directory()
            .unwrap_or_else(|| self.config.shared_directory().to_path_buf());
        let entries = sources
            .iter()
            .map(|source| copy_source(&shared_directory, source, destination_policy))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(SendFilesOk::new(entries))
    }
}

fn copy_source(
    shared_directory: &Path,
    source: &SendSourcePath,
    destination_policy: ExistingDestinationPolicy,
) -> Result<SentEntry, SendFilesError> {
    let source_path = source.as_path();
    let metadata = fs::symlink_metadata(source_path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            SendFilesError::SourceNotFound {
                path: source_path.to_path_buf(),
            }
        } else {
            ExternalError::FileSystem {
                action: "read",
                path: source_path.to_path_buf(),
                source: error,
            }
            .into()
        }
    })?;
    let source_type = metadata.file_type();
    if !source_type.is_file() && !source_type.is_dir() {
        return Err(SendFilesError::SourceUnsupported {
            path: source_path.to_path_buf(),
        });
    }

    let transfer_name = source.transfer_name().clone();
    let destination = shared_directory.join(transfer_name.to_string());
    fs::create_dir_all(shared_directory).map_err(|source| ExternalError::FileSystem {
        action: "create",
        path: shared_directory.to_path_buf(),
        source,
    })?;
    if let Some(destination_type) = existing_destination_type(&destination)? {
        let refreshes_file = source_type.is_file()
            && destination_type.is_file()
            && destination_policy == ExistingDestinationPolicy::RefreshFiles;
        if !refreshes_file {
            if destination_policy != ExistingDestinationPolicy::Replace {
                return Err(SendFilesError::DestinationExists { path: destination });
            }
            remove_path(&destination)?;
        }
    }

    if source_type.is_dir() {
        copy_directory(source_path, &destination).map_err(|error| match error {
            CopyDirectoryError::Unsupported { path } => SendFilesError::SourceUnsupported { path },
            error @ CopyDirectoryError::FileSystem { .. } => {
                SendFilesError::External(error.into_external())
            }
        })?;
    } else {
        fs::copy(source_path, &destination).map_err(|source| ExternalError::FileSystem {
            action: "copy",
            path: source_path.to_path_buf(),
            source,
        })?;
    }
    Ok(SentEntry::new(transfer_name))
}

fn existing_destination_type(path: &Path) -> Result<Option<fs::FileType>, SendFilesError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ExternalError::FileSystem {
            action: "read",
            path: path.to_path_buf(),
            source,
        }
        .into()),
    }
}

fn default_sources(default_directory: &Path) -> Result<Vec<SendSourcePath>, SendFilesError> {
    let metadata = fs::symlink_metadata(default_directory).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            SendFilesError::DefaultSourceNotFound {
                path: default_directory.to_path_buf(),
            }
        } else {
            ExternalError::FileSystem {
                action: "read",
                path: default_directory.to_path_buf(),
                source: error,
            }
            .into()
        }
    })?;
    if !metadata.file_type().is_dir() {
        return Err(SendFilesError::SourceUnsupported {
            path: default_directory.to_path_buf(),
        });
    }

    let mut paths = fs::read_dir(default_directory)
        .map_err(|source| ExternalError::FileSystem {
            action: "read",
            path: default_directory.to_path_buf(),
            source,
        })?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|source| ExternalError::FileSystem {
                    action: "read entry in",
                    path: default_directory.to_path_buf(),
                    source,
                })
        })
        .collect::<Result<Vec<PathBuf>, _>>()?;
    paths.sort();
    if paths.is_empty() {
        return Err(SendFilesError::DefaultSourceEmpty {
            path: default_directory.to_path_buf(),
        });
    }
    paths.into_iter().map(SendSourcePath::try_new).collect()
}
