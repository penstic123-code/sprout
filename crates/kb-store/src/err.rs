//! 把底层错误（SQLite、文件）统一成 kb_domain::StoreError。

use std::fmt::Display;

use kb_domain::StoreError;

pub type Res<T> = Result<T, StoreError>;

pub fn fail(e: impl Display) -> StoreError {
    StoreError::Failed(e.to_string())
}
