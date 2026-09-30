use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    InvalidRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Busy(String),
    #[error(transparent)]
    Backend(Box<dyn std::error::Error + Send + Sync>),
    #[error(
        "guest control did not become ready within {0}s; open the desktop or inspect docker logs for installation progress"
    )]
    ReadinessTimeout(u64),
}
