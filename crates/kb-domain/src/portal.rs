//! 传送门组件的数据和纯规则（design/map.md 第 6 节）：指向卡、区域、地图或主地图的贴纸传送门。
//! 存在 Component::data 里（kind = "portal"），不建笔记、不改表结构。画法在 kb-scene components/portal.rs，命令在 kb-command update_portal.rs。

use serde::{Deserialize, Serialize};

use crate::Id;

pub const KIND: &str = "portal";

/// 支持的四种贴纸样式键（对应主题 `[deco.portal_<名>]`）。
pub const LOOKS: &[&str] = &["arch", "car", "train", "plane"];

/// 传送门数据：目的地 id、贴纸样式名、可选封面图（库内 `files/<名>`）。
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Portal {
    pub to: Id,
    #[serde(default = "default_arch")]
    pub look: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

fn default_arch() -> String {
    "arch".into()
}

/// 目的地默认样式：区域和卡默认拱门 `"arch"`，地图默认火车 `"train"`。
pub fn default_look(is_map: bool) -> &'static str {
    if is_map { "train" } else { "arch" }
}

/// 是不是内置支持的传送门样式名。
pub fn is_valid_look(look: &str) -> bool {
    LOOKS.contains(&look)
}

/// 样式名对应的贴纸键（未知样式回退到拱门）。
pub fn deco_name(look: &str) -> &'static str {
    match look {
        "car" => "portal_car",
        "train" => "portal_train",
        "plane" => "portal_plane",
        _ => "portal_arch",
    }
}

/// 样式在界面上的中文名。
pub fn look_label(look: &str) -> &'static str {
    match look {
        "arch" => "拱门",
        "car" => "汽车",
        "train" => "火车",
        "plane" => "飞机",
        _ => "拱门",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_look_and_deco_mapping() {
        assert_eq!(default_look(false), "arch");
        assert_eq!(default_look(true), "train");
        assert!(is_valid_look("arch"));
        assert!(is_valid_look("car"));
        assert!(is_valid_look("train"));
        assert!(is_valid_look("plane"));
        assert!(!is_valid_look("ship"));
        assert_eq!(deco_name("arch"), "portal_arch");
        assert_eq!(deco_name("car"), "portal_car");
        assert_eq!(deco_name("train"), "portal_train");
        assert_eq!(deco_name("plane"), "portal_plane");
        assert_eq!(deco_name("unknown"), "portal_arch");
    }
}
