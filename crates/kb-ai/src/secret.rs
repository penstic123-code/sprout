//! API 密钥：存在 Windows 凭据管理器里，不写进任何文件和日志。每条走密钥的连接各一个账户（`ChatBackend::account`）。

use keyring::Entry;

const SERVICE: &str = "knowledge-engine";
/// 账户名（Claude 的沿用老名字，已存的密钥不丢）。
pub const CLAUDE: &str = "anthropic-api-key";
pub const DEEPSEEK: &str = "deepseek-api-key";
pub const GEMINI: &str = "gemini-api-key";

fn entry(account: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, account).map_err(|e| e.to_string())
}

/// 没存过返回 `Ok(None)`。
pub fn get(account: &str) -> Result<Option<String>, String> {
    match entry(account)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn set(account: &str, key: &str) -> Result<(), String> {
    entry(account)?.set_password(key.trim()).map_err(|e| e.to_string())
}

pub fn clear(account: &str) -> Result<(), String> {
    match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
