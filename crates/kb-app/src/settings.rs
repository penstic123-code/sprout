//! kb-app 的设置：命令线程（ops.rs 的 Worker，经 `Ai`）读一次、持有一份，改了再读一次；
//! 整理定时器直接用这一份，界面拿到的是命令线程发来的 `Arc`（`Reply::Opened`），不自己读盘。
//! 命令层（kb-command）的设置由 vault.rs 在打开知识库时交给 Engine，不在这里。

use std::path::Path;

const LINK_DEFAULTS: &str = include_str!("../../../assets/link/defaults.toml");

/// 标题自动链接 `[link]`（chat/links.rs 用）。
#[derive(Clone, Debug)]
pub struct LinkSettings {
    pub min_chars: usize,
    pub preview_lines: usize,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub ai: kb_ai::Settings,
    pub link: LinkSettings,
}

impl Settings {
    /// 知识库文件夹里的 `settings.toml` 叠在默认值上；vault 为 None 只用默认。
    pub fn load(vault: Option<&Path>) -> Result<Self, String> {
        let all = kb_settings::load(LINK_DEFAULTS, vault)?;
        let get = |k: &str| all.get("link").and_then(|t| t.get(k)).and_then(|v| v.as_integer()).unwrap_or(1).max(1) as usize;
        let link = LinkSettings { min_chars: get("min_chars"), preview_lines: get("preview_lines") };
        Ok(Self { ai: kb_ai::Settings::load(vault)?, link })
    }
}
