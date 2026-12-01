use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("process {0} not found")]
    ProcessNotFound(u32),

    #[error("unsafe target: {0}")]
    UnsafeTarget(String),

    #[error("stale process (PID reuse?): {0}")]
    StaleProcess(String),

    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("docker unavailable: {0}")]
    DockerUnavailable(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;
