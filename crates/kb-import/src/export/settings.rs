//! 导出的设置：默认值在 `assets/reader/defaults.toml` 的 `[export]`（和 `[import]` 同一个文件），知识库 `settings.toml` 逐项覆盖。
//! 颜色：实例样式覆盖里调色盘写的色板名 → JSON Canvas 预设色（design/export.md 第 4 节）。

use std::{
    collections::HashMap,
    path::Path,
};

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../../assets/reader/defaults.toml");
/// 旧色板名指回七色的表归主题（`[palette_alias]`）；导出直接读主题文件里的这一张，不另抄一份。
const THEME: &str = include_str!("../../../../assets/theme/default.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    /// 每几个单元（一篇笔记或一块白板）报一次进度。
    pub chunk: usize,
    /// 色板名 → Canvas 预设色（"1"–"6"）。
    pub colors: HashMap<String, String>,
    #[serde(skip)]
    alias: HashMap<String, String>,
}

impl Settings {
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let mut all = kb_settings::load(DEFAULTS, vault)?;
        let mut s: Settings = all.remove("export").ok_or("导出设置缺 [export]")?.try_into().map_err(|e| format!("导出设置不对：{e}"))?;
        let theme: toml::Table = THEME.parse().map_err(|e| format!("主题坏了：{e}"))?;
        s.alias = theme.get("palette_alias").and_then(|t| t.as_table()).into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        Ok(s)
    }

    /// 样式覆盖文本（主题 NodePatch 的 TOML）→ Canvas 颜色。覆盖的格式归主题，这里只读调色盘写的 `tint` 一个键；
    /// 没涂色、写坏了、色板不在表里都是 None（不写颜色）。
    pub fn colour(&self, style: Option<&str>) -> Option<String> {
        let t: toml::Table = style?.parse().ok()?;
        let tint = t.get("tint")?.as_str()?;
        let name = self.alias.get(tint).map_or(tint, String::as_str);
        self.colors.get(name).cloned()
    }
}
