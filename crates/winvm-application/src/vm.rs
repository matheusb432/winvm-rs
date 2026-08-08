use std::{io, path::PathBuf};

use thiserror::Error;

pub mod create_vm;
pub mod get_vm_status;
pub mod open_vm;
pub mod send_files;
pub mod start_vm;
pub mod stop_vm;
pub mod test_release;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmStatus {
    NotCreated,
    Provisioning,
    Stopped,
    Running,
    Unknown,
}

#[derive(Debug, Error)]
pub enum ExternalError {
    #[error("backend tool not found on PATH: {tool}")]
    ToolUnavailable {
        tool: &'static str,
        #[source]
        source: io::Error,
    },

    #[error("backend command failed: {message}")]
    Command { message: String },

    #[error("failed to {action} {}: {source}", path.display())]
    FileSystem {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
