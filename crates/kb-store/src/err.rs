//! 把底层错误（SQLite、文件）统一成 kb_domain::StoreError。

use std::fmt::Display;

use kb_domain::StoreError;

pub type Res<T> = Result<T, StoreError>;

/// 写文件失败是不是"过一会儿会好"：被别的程序暂时占着（杀毒、OneDrive、编辑器）。
/// 错误在 `StoreError::Failed` 里只剩文字，操作系统错误码在文字末尾（`(os error N)`，不受界面语言影响），所以从那里取。
/// 5 拒绝访问、32/33 共享冲突/锁定冲突、1224 被映射的文件占着（Windows），11/13/16 EAGAIN/EACCES/EBUSY（Unix）算暂时；
/// 其余（名字或路径非法 123/206/3、目录不在、盘满……）和没有错误码的都算永久，重试没有用。
pub fn is_transient(e: &StoreError) -> bool {
    let StoreError::Failed(msg) = e else { return false };
    msg.rsplit_once("(os error ").and_then(|(_, rest)| rest.strip_suffix(')')?.parse::<i32>().ok()).is_some_and(|code| matches!(code, 5 | 32 | 33 | 1224 | 11 | 13 | 16))
}

pub fn fail(e: impl Display) -> StoreError {
    StoreError::Failed(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_os_error_code() {
        let io = |code: i32| fail(std::io::Error::from_raw_os_error(code));
        for code in [5, 32, 33] {
            assert!(is_transient(&io(code)), "{code}");
        }
        for code in [3, 123, 206, 112] {
            assert!(!is_transient(&io(code)), "{code}");
        }
        assert!(!is_transient(&fail("没有错误码的")));
        assert!(!is_transient(&StoreError::Busy));
    }
}
