//! 命令层设置：默认值在 `assets/commands/defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖（kb-settings）。

use std::path::Path;

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/commands/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    pub replay: ReplaySettings,
    pub relations: RelationSettings,
    pub topic: TopicSettings,
    pub space: SpaceSettings,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpaceSettings {
    pub slot: [f64; 2],
    pub scale: f64,
    pub pad: f64,
    /// 每个框显示几条合并线（kb-scene 用，命令层不读）。
    pub lines: usize,
}

impl SpaceSettings {
    pub fn geometry(&self) -> kb_layout::space::Geometry {
        kb_layout::space::Geometry { slot: self.slot, scale: self.scale, pad: self.pad }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct TopicSettings {
    /// 新主题卡放在成员上方多远（世界坐标）。
    pub gap: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RelationSettings {
    /// 每张卡同时挂着的建议关系上限（design/organize.md 自动连接）。
    pub suggest_cap: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReplaySettings {
    pub cache_size: usize,
}

impl Settings {
    /// vault 为 None：只用默认值（测试、没有知识库文件夹的场合）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        toml::Value::Table(kb_settings::load(DEFAULTS, vault)?).try_into().map_err(|e| format!("命令层设置不对：{e}"))
    }
}
