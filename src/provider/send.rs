use std::path::{Path, PathBuf};

use nutype::nutype;

use super::ProviderError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendRequest {
    pub force: bool,
    pub paths: Vec<PathBuf>,
}

impl SendRequest {
    pub const DEFAULT_SOURCE_DIR: &'static str = "shared-vm";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReport {
    pub entries: Vec<SentEntry>,
    pub guest_root: GuestRoot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEntry {
    pub source: PathBuf,
    pub host_dest: PathBuf,
    pub name: TransferName,
    pub guest_dest: GuestPath,
}

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct TransferName(String);

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct GuestPath(String);

#[nutype(validate(not_empty), derive(Debug, Clone, PartialEq, Eq, Display))]
pub struct GuestRoot(String);

impl SentEntry {
    pub fn for_shared_root(
        source: PathBuf,
        host_dest: PathBuf,
        name: TransferName,
    ) -> Result<Self, ProviderError> {
        let guest_dest = GuestPath::try_new(format!("Desktop\\Shared\\{name}")).map_err(|err| {
            ProviderError::TransferNameInvalid {
                path: PathBuf::from(name.to_string()),
                reason: err.to_string(),
            }
        })?;
        Ok(Self {
            source,
            host_dest,
            name,
            guest_dest,
        })
    }
}

impl TransferName {
    pub fn from_source_path(path: &Path) -> Result<Self, ProviderError> {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Err(ProviderError::TransferNameInvalid {
                path: path.to_path_buf(),
                reason: "source path must end in a UTF-8 file or directory name".to_owned(),
            });
        };
        Self::try_new(name.to_owned()).map_err(|err| ProviderError::TransferNameInvalid {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })
    }
}

pub fn select_sources(
    explicit_sources: &[PathBuf],
    default_sources: impl FnOnce() -> Result<Vec<PathBuf>, ProviderError>,
) -> Result<Vec<PathBuf>, ProviderError> {
    if explicit_sources.is_empty() {
        default_sources()
    } else {
        Ok(explicit_sources.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_sources_uses_explicit_paths_without_loading_default_sources() {
        let explicit = vec![PathBuf::from("dist/app.exe")];

        let selected = select_sources(&explicit, || panic!("default sources should not load"))
            .expect("explicit sources should be selected");

        assert_eq!(selected, explicit);
    }

    #[test]
    fn select_sources_loads_default_sources_when_no_explicit_paths_are_given() {
        let selected = select_sources(&[], || Ok(vec![PathBuf::from("shared-vm/hello.txt")]))
            .expect("default sources should be selected");

        assert_eq!(selected, [PathBuf::from("shared-vm/hello.txt")]);
    }
}
