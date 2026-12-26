//! 用户此刻在看什么（哪块白板 / 子白板、选中了什么），和由它排出的文字。只有开着的软件知道，所以由主人带给 `answer`；
//! MCP 的 `board_summary`（不指定白板时）和 `kb <库> here` 都从这里出，卡和白板行的写法归 kb-command summary.rs。

use kb_command::{board_summary, clip, selected_lines, shorten, Engine};
use kb_domain::Id;

/// 软件界面交给命令线程的一份现状。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// 眼前这块：区域（白板）或框实例（子白板）。还没看过任何白板是 None。
    pub here: Option<Id>,
    /// 选中的实例 / 区域。
    pub selected: Vec<Id>,
    /// 停在别的页时是 false：`here` 是刚才看的那块，选中不带过来。
    pub on_board: bool,
    /// 正看着的那张地图和视野中心（kb-command `Centre`）：没给坐标的卡放这附近。停在别的页、开着子白板时是 None。
    pub centre: Option<kb_command::Centre>,
}

/// `board_summary` 的回答。`view` = None：软件没开着（主人是 kb-mcp / kb 自己）。
pub(crate) fn summary(engine: &Engine, view: Option<&View>, key: Option<&str>) -> Result<String, String> {
    let (snap, settings) = (engine.store().snapshot(), engine.settings());
    let board = |key: Option<&str>| board_summary(&snap, settings, key, settings.summary.max_items);
    let text = match (key, view) {
        (Some(key), _) => board(Some(key))?,
        (None, None) => format!("（软件没开着，不知道用户正在看哪块；下面是主地图）\n{}", board(None)?),
        (None, Some(view)) => {
            // 刚才看的那块可能已经删了。
            let here = view.here.filter(|id| snap.regions.contains_key(id) || snap.instance(*id).is_some()).map(|id| id.to_string());
            let status = match (&here, view.on_board) {
                (None, _) => "（软件开着，但不知道用户在看哪块；下面是主地图）",
                (Some(_), true) => "（下面是用户正在看的这块）",
                (Some(_), false) => "（用户现在不在白板页；下面是刚才看的那块）",
            };
            let picked = selected_lines(&snap, settings, &view.selected);
            let mut out = vec![status.to_string()];
            // 选中的排在前面：截断时先保住用户指着的东西。
            if !picked.is_empty() {
                out.push(clip(picked.join("\n"), settings.output.max_chars));
            }
            out.push(board(here.as_deref())?);
            out.join("\n")
        }
    };
    shorten(&text, engine.store())
}

/// `here` 的回答：软件没开着、或没有可说的就是空的；总长有上限。
pub(crate) fn here(engine: &Engine, view: Option<&View>) -> Result<String, String> {
    match view {
        Some(v) if v.here.is_some() || !v.selected.is_empty() => Ok(clip(summary(engine, view, None)?, engine.settings().here.max_chars)),
        _ => Ok(String::new()),
    }
}
