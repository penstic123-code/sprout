use std::fmt::Display;

use kb_domain::StoreError;

pub type Res<T> = Result<T, StoreError>;

pub fn fail(e: impl Display) -> StoreError {
    StoreError::Failed(e.to_string())
}
