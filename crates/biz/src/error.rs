use std::error::Error;

use thiserror::Error;

pub type BizResult<T> = Result<T, BizError>;

#[derive(Debug, Error)]
pub enum BizError {
    #[error("{0}")]
    InvalidArgument(String),
    #[error("note {0} not found")]
    NotFound(String),
    #[error("storage failure")]
    Storage(#[source] Box<dyn Error + Send + Sync>),
}

impl BizError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidArgument(message.into())
    }

    pub fn storage(source: impl Error + Send + Sync + 'static) -> Self {
        Self::Storage(Box::new(source))
    }
}
