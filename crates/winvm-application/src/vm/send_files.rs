use std::{
    fmt,
    path::{Path, PathBuf},
};

use thiserror::Error;

use super::ExternalError;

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
    Default,
    Explicit(Vec<SendSourcePath>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFiles {
    sources: SendSources,
    destination_policy: ExistingDestinationPolicy,
}

impl SendFiles {
    pub const DEFAULT_SOURCE_DIRECTORY: &'static str = "shared-vm";

    pub fn try_from_paths(
        paths: Vec<PathBuf>,
        destination_policy: ExistingDestinationPolicy,
    ) -> Result<Self, SendFilesError> {
        let sources = if paths.is_empty() {
            SendSources::Default
        } else {
            SendSources::Explicit(
                paths
                    .into_iter()
                    .map(SendSourcePath::try_new)
                    .collect::<Result<Vec<_>, _>>()?,
            )
        };
        Ok(Self {
            sources,
            destination_policy,
        })
    }

    #[must_use]
    pub fn into_parts(self) -> (Option<Vec<SendSourcePath>>, ExistingDestinationPolicy) {
        let sources = match self.sources {
            SendSources::Default => None,
            SendSources::Explicit(sources) => Some(sources),
        };
        (sources, self.destination_policy)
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

pub trait FileSender {
    fn send_files(&self, request: SendFiles) -> Result<SendFilesOk, SendFilesError>;
}

#[derive(Debug, Error)]
pub enum SendFilesError {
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

    #[error(transparent)]
    External(#[from] ExternalError),
}

pub fn execute(
    request: SendFiles,
    sender: &impl FileSender,
) -> Result<SendFilesOk, SendFilesError> {
    sender.send_files(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_transport_paths_select_the_default_source_directory() {
        let request =
            SendFiles::try_from_paths(Vec::new(), ExistingDestinationPolicy::RefreshFiles).unwrap();

        assert_eq!(request.into_parts().0, None);
    }

    #[test]
    fn explicit_transport_paths_are_domain_typed() {
        let request = SendFiles::try_from_paths(
            vec![PathBuf::from("dist/app.exe")],
            ExistingDestinationPolicy::Replace,
        )
        .unwrap();

        let (sources, destination_policy) = request.into_parts();
        let sources = sources.unwrap();
        assert_eq!(sources[0].as_path(), Path::new("dist/app.exe"));
        assert_eq!(destination_policy, ExistingDestinationPolicy::Replace);
    }
}
