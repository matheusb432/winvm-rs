use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use thiserror::Error;

use super::vm_client::VmClient;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExistingDestinationPolicy {
    RefreshFiles,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendSourcePath {
    path: PathBuf,
    transfer_name: TransferName,
}

impl SendSourcePath {
    pub fn try_new(path: PathBuf) -> Result<Self, SendFilesError> {
        let transfer_name = TransferName::from_source_path(&path)?;
        Ok(Self {
            path,
            transfer_name,
        })
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn transfer_name(&self) -> &TransferName {
        &self.transfer_name
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SendSources {
    DefaultDirectory(DefaultSendDirectory),
    Explicit(ExplicitSendSources),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DefaultSendDirectory(PathBuf);

impl DefaultSendDirectory {
    fn try_new(path: PathBuf) -> Result<Self, SendFilesError> {
        if !path.is_absolute() {
            return Err(SendFilesError::DefaultSourceNotAbsolute { path });
        }
        Ok(Self(path))
    }

    fn as_path(&self) -> &Path {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExplicitSendSources(Vec<SendSourcePath>);

impl ExplicitSendSources {
    fn try_from_paths(paths: Vec<PathBuf>) -> Result<Self, SendFilesError> {
        if paths.is_empty() {
            return Err(SendFilesError::ExplicitSourcesEmpty);
        }
        paths
            .into_iter()
            .map(SendSourcePath::try_new)
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFiles {
    sources: SendSources,
    destination_policy: ExistingDestinationPolicy,
}

impl SendFiles {
    pub fn try_from_default_directory(
        path: PathBuf,
        destination_policy: ExistingDestinationPolicy,
    ) -> Result<Self, SendFilesError> {
        Ok(Self {
            sources: SendSources::DefaultDirectory(DefaultSendDirectory::try_new(path)?),
            destination_policy,
        })
    }

    pub fn try_from_paths(
        paths: Vec<PathBuf>,
        destination_policy: ExistingDestinationPolicy,
    ) -> Result<Self, SendFilesError> {
        Ok(Self {
            sources: SendSources::Explicit(ExplicitSendSources::try_from_paths(paths)?),
            destination_policy,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferName(String);

impl TransferName {
    fn from_source_path(path: &Path) -> Result<Self, SendFilesError> {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Err(SendFilesError::TransferNameInvalid {
                path: path.to_path_buf(),
                reason: "source path must end in a UTF-8 file or directory name".to_owned(),
            });
        };
        if name.is_empty() {
            return Err(SendFilesError::TransferNameInvalid {
                path: path.to_path_buf(),
                reason: "transfer name cannot be empty".to_owned(),
            });
        }
        Ok(Self(name.to_owned()))
    }
}

impl fmt::Display for TransferName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestPath(String);

impl GuestPath {
    fn for_transfer(name: &TransferName) -> Self {
        Self(format!("Desktop\\Shared\\{name}"))
    }
}

impl fmt::Display for GuestPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEntry {
    name: TransferName,
    guest_destination: GuestPath,
}

impl SentEntry {
    #[must_use]
    pub fn new(name: TransferName) -> Self {
        let guest_destination = GuestPath::for_transfer(&name);
        Self {
            name,
            guest_destination,
        }
    }

    #[must_use]
    pub fn name(&self) -> &TransferName {
        &self.name
    }

    #[must_use]
    pub fn guest_destination(&self) -> &GuestPath {
        &self.guest_destination
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFilesOk {
    entries: Vec<SentEntry>,
}

impl SendFilesOk {
    #[must_use]
    pub fn new(entries: Vec<SentEntry>) -> Self {
        Self { entries }
    }

    #[must_use]
    pub fn entries(&self) -> &[SentEntry] {
        &self.entries
    }

    #[must_use]
    pub const fn guest_root() -> &'static str {
        "\\\\host.lan\\Data"
    }
}

#[derive(Debug, Error)]
pub enum SendFilesError {
    #[error("default send folder must use an absolute path: {}", path.display())]
    DefaultSourceNotAbsolute { path: PathBuf },

    #[error("explicit send requires at least one source path")]
    ExplicitSourcesEmpty,

    #[error("send source not found: {}", path.display())]
    SourceNotFound { path: PathBuf },

    #[error("send source is not a regular file or directory: {}", path.display())]
    SourceUnsupported { path: PathBuf },

    #[error("default send folder not found: {}", path.display())]
    DefaultSourceNotFound { path: PathBuf },

    #[error("default send folder is empty: {}", path.display())]
    DefaultSourceEmpty { path: PathBuf },

    #[error("destination already exists: {}", path.display())]
    DestinationExists { path: PathBuf },

    #[error("invalid transfer name for {}: {reason}", path.display())]
    TransferNameInvalid { path: PathBuf, reason: String },

    #[error("failed to {action} {}: {source}", path.display())]
    FileSystem {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[cqrsy::command]
pub fn execute(request: SendFiles, client: &impl VmClient) -> Result<SendFilesOk, SendFilesError> {
    let SendFiles {
        sources,
        destination_policy,
    } = request;
    let sources = match sources {
        SendSources::DefaultDirectory(directory) => default_sources(directory.as_path())?,
        SendSources::Explicit(sources) => sources.0,
    };
    // Sending remains available offline when Docker discovery fails.
    let shared_directory = client
        .discover_shared_directory()
        .ok()
        .flatten()
        .unwrap_or_else(|| client.configured_shared_directory().to_path_buf());
    let entries = sources
        .iter()
        .map(|source| copy_source(&shared_directory, source, destination_policy))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SendFilesOk::new(entries))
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
            SendFilesError::FileSystem {
                action: "read",
                path: source_path.to_path_buf(),
                source: error,
            }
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
    fs::create_dir_all(shared_directory).map_err(|source| SendFilesError::FileSystem {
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
        copy_directory(source_path, &destination)?;
    } else {
        fs::copy(source_path, &destination).map_err(|source| SendFilesError::FileSystem {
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
        Err(source) => Err(SendFilesError::FileSystem {
            action: "read",
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn default_sources(default_directory: &Path) -> Result<Vec<SendSourcePath>, SendFilesError> {
    let metadata = fs::symlink_metadata(default_directory).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            SendFilesError::DefaultSourceNotFound {
                path: default_directory.to_path_buf(),
            }
        } else {
            SendFilesError::FileSystem {
                action: "read",
                path: default_directory.to_path_buf(),
                source: error,
            }
        }
    })?;
    if !metadata.file_type().is_dir() {
        return Err(SendFilesError::SourceUnsupported {
            path: default_directory.to_path_buf(),
        });
    }

    let mut paths = fs::read_dir(default_directory)
        .map_err(|source| SendFilesError::FileSystem {
            action: "read",
            path: default_directory.to_path_buf(),
            source,
        })?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|source| SendFilesError::FileSystem {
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

fn copy_directory(source: &Path, destination: &Path) -> Result<(), SendFilesError> {
    fs::create_dir_all(destination).map_err(|source| SendFilesError::FileSystem {
        action: "create",
        path: destination.to_path_buf(),
        source,
    })?;
    for entry in fs::read_dir(source).map_err(|error| SendFilesError::FileSystem {
        action: "read",
        path: source.to_path_buf(),
        source: error,
    })? {
        let entry = entry.map_err(|error| SendFilesError::FileSystem {
            action: "read entry in",
            path: source.to_path_buf(),
            source: error,
        })?;
        let entry_source = entry.path();
        let entry_destination = destination.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|source| SendFilesError::FileSystem {
                action: "read type of",
                path: entry_source.clone(),
                source,
            })?;
        if file_type.is_dir() {
            copy_directory(&entry_source, &entry_destination)?;
        } else if file_type.is_file() {
            fs::copy(&entry_source, &entry_destination).map_err(|source| {
                SendFilesError::FileSystem {
                    action: "copy",
                    path: entry_source,
                    source,
                }
            })?;
        } else {
            return Err(SendFilesError::SourceUnsupported { path: entry_source });
        }
    }
    Ok(())
}

fn remove_path(path: &Path) -> Result<(), SendFilesError> {
    let metadata = fs::symlink_metadata(path).map_err(|source| SendFilesError::FileSystem {
        action: "read",
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path).map_err(|source| SendFilesError::FileSystem {
            action: "remove",
            path: path.to_path_buf(),
            source,
        })
    } else {
        fs::remove_file(path).map_err(|source| SendFilesError::FileSystem {
            action: "remove",
            path: path.to_path_buf(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;
    use crate::vm::{send_files, test_support::TestVmClient, vm_client::VmContainerState};

    #[test]
    fn default_source_directory_must_be_absolute() {
        let error = SendFiles::try_from_default_directory(
            PathBuf::from("shared-vm"),
            ExistingDestinationPolicy::RefreshFiles,
        )
        .unwrap_err();

        assert!(matches!(
            error,
            SendFilesError::DefaultSourceNotAbsolute { .. }
        ));
    }

    #[test]
    fn explicit_source_paths_cannot_be_empty() {
        let error = SendFiles::try_from_paths(Vec::new(), ExistingDestinationPolicy::RefreshFiles)
            .unwrap_err();

        assert!(matches!(error, SendFilesError::ExplicitSourcesEmpty));
    }

    #[test]
    fn send_reads_default_sources_from_the_request_directory() {
        let directory = TempDir::new().unwrap();
        let source_directory = directory.path().join("static-shared-vm");
        let shared = directory.path().join("shared");
        fs::create_dir_all(&source_directory).unwrap();
        fs::write(source_directory.join("hello.txt"), "hello").unwrap();
        let client = TestVmClient::new(VmContainerState::NotCreated)
            .with_shared_directories(shared.clone(), None);
        let request = SendFiles::try_from_default_directory(
            source_directory,
            ExistingDestinationPolicy::RefreshFiles,
        )
        .unwrap();

        send_files::execute(request, &client).unwrap();

        assert_eq!(
            fs::read_to_string(shared.join("hello.txt")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn send_refreshes_a_file_in_the_configured_directory_when_discovery_fails() {
        let directory = TempDir::new().unwrap();
        let source = directory.path().join("app.exe");
        let shared = directory.path().join("shared");
        fs::write(&source, "new").unwrap();
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join("app.exe"), "old").unwrap();
        let client = TestVmClient::new(VmContainerState::NotCreated)
            .with_shared_directories(shared.clone(), None)
            .with_shared_discovery_failure();
        let request =
            SendFiles::try_from_paths(vec![source], ExistingDestinationPolicy::RefreshFiles)
                .unwrap();

        let result = send_files::execute(request, &client).unwrap();

        assert_eq!(fs::read_to_string(shared.join("app.exe")).unwrap(), "new");
        assert_eq!(result.entries()[0].name().to_string(), "app.exe");
    }

    #[test]
    fn send_requires_replace_policy_for_an_existing_directory() {
        let directory = TempDir::new().unwrap();
        let source = directory.path().join("assets");
        let shared = directory.path().join("shared");
        fs::create_dir_all(source.join("icons")).unwrap();
        fs::write(source.join("icons/new.ico"), "new").unwrap();
        fs::create_dir_all(shared.join("assets")).unwrap();
        fs::write(shared.join("assets/old.txt"), "old").unwrap();
        let client = TestVmClient::new(VmContainerState::NotCreated)
            .with_shared_directories(shared.clone(), None);

        let error = send_files::execute(
            SendFiles::try_from_paths(
                vec![source.clone()],
                ExistingDestinationPolicy::RefreshFiles,
            )
            .unwrap(),
            &client,
        )
        .unwrap_err();
        assert!(matches!(error, SendFilesError::DestinationExists { .. }));

        send_files::execute(
            SendFiles::try_from_paths(vec![source], ExistingDestinationPolicy::Replace).unwrap(),
            &client,
        )
        .unwrap();

        assert!(!shared.join("assets/old.txt").exists());
        assert_eq!(
            fs::read_to_string(shared.join("assets/icons/new.ico")).unwrap(),
            "new"
        );
    }
}
