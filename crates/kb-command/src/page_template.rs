//! 自建页面的模板和"加一块"的几种（design/views.md「页面」）：都是数据（`assets/pages/`），这里只读、只换算。
//! 模板、加块写的位置和大小是格子数，建的时候乘设置 `[page] grid` 换成页面坐标（组件存中心 + 大小，和白板上一样）。
//! 命令 update_page 建组件、界面列"加一块"的按钮都从这里取，模板怎么读只有一份。

use std::sync::LazyLock;

use kb_domain::{progress, relation_board, sheet, view, Component, Id};
use serde::Deserialize;
use serde_json::Value;

use crate::{ids::new_id, settings::PageSettings};

/// 加一种默认页 = `assets/pages/` 新文件 + 这里一行。
const TEMPLATES: &[(&str, &str)] = &[("home", include_str!("../../../assets/pages/home.toml")), ("plan", include_str!("../../../assets/pages/plan.toml"))];
const BLOCKS: &str = include_str!("../../../assets/pages/blocks.toml");

/// 页面上的一块：一个组件。at、size 是格子数；不写 at = 放到页面最下面（update_page 算）。
#[derive(Clone, Debug, Deserialize)]
pub struct Block {
    pub kind: String,
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    pub size: [f64; 2],
    /// 那种组件自己的数据（视图见 kb-domain view.rs）。
    pub data: Value,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Template {
    pub name: String,
    #[serde(default, rename = "component")]
    pub blocks: Vec<Block>,
}

/// "加一块"的一种：按钮上的字 + 一块。
#[derive(Clone, Debug, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(flatten)]
    pub block: Block,
}

/// 模板只解析一次（toml 只在 LazyLock 里解析，check-rules R25）。
static PARSED: LazyLock<Vec<(&str, Result<Template, String>)>> = LazyLock::new(|| TEMPLATES.iter().map(|(n, text)| (*n, toml::from_str(text).map_err(|e| format!("页面模板 {n} 坏了：{e}")))).collect());

/// 模板名 → 模板。
pub fn template(name: &str) -> Result<Template, String> {
    let (_, t) = PARSED.iter().find(|(n, _)| *n == name).ok_or_else(|| format!("没有这个页面模板：{name}（有 {}）", TEMPLATES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join("、")))?;
    t.clone()
}

#[derive(Deserialize)]
struct File {
    block: Vec<Preset>,
    /// 画法的界面名（块的 ⋯ 菜单"怎么排"）：每种 `view::Show` 一行。
    shows: std::collections::BTreeMap<String, String>,
}

/// 只解析一次：界面每帧（"加一块"展开时）、每个点击都会问，不能每次重新解析 TOML。
static BLOCKS_FILE: LazyLock<File> = LazyLock::new(|| toml::from_str(BLOCKS).expect("assets/pages/blocks.toml 坏了"));

/// "加一块"能选的几种（文件编进程序，坏了是开发时的错）。
pub fn presets() -> &'static [Preset] {
    &BLOCKS_FILE.block
}

/// 一种画法在菜单里叫什么（blocks.toml `[shows]`；少一行是开发时的错，有测试守着）。
pub fn show_name(show: view::Show) -> &'static str {
    BLOCKS_FILE.shows.get(show.key()).expect("blocks.toml [shows] 缺这种画法").as_str()
}

/// 一块 → 页面 `region` 上的组件：`at`（格子）换成中心、`size`（格子）换成页面单位，最小 `[page] min` 格。
/// 数据按种类核一遍（视图要解析得了），写进库的总是合法的。
pub fn component(b: &Block, at: [f64; 2], region: Id, page: &PageSettings) -> Result<Component, String> {
    let data = match b.kind.as_str() {
        view::KIND => {
            let v: view::View = serde_json::from_value(b.data.clone()).map_err(|e| format!("视图数据不对：{e}"))?;
            serde_json::to_string(&v).map_err(|e| e.to_string())?
        }
        sheet::KIND => {
            let t: sheet::Sheet = serde_json::from_value(b.data.clone()).map_err(|e| format!("表格数据不对：{e}"))?;
            serde_json::to_string(&t).map_err(|e| e.to_string())?
        }
        progress::KIND | relation_board::KIND => b.data.to_string(),
        k => return Err(format!("页面上放不了这种组件：{k}（可放 {}、{}、{}、{}）", view::KIND, sheet::KIND, progress::KIND, relation_board::KIND)),
    };
    let g = page.grid;
    let cells = [0, 1].map(|a| b.size[a].round().max(page.min[a]));
    // 横向放不下就收窄到整宽；位置夹在页面里（格子从 0 数）。
    let cols = (page.width / g).floor();
    let w = cells[0].min(cols);
    let x = at[0].round().clamp(0.0, cols - w);
    let y = at[1].round().max(0.0);
    let size = [w * g, cells[1] * g];
    let pos = [x * g + size[0] / 2.0, y * g + size[1] / 2.0];
    Ok(Component { id: new_id(), kind: b.kind.clone(), region, parent: None, pos, size: Some(size), z: 0.0, data })
}

/// 页面上已有组件的最下沿（格子数，向上取整）：不写 at 的块放在这里。
pub fn bottom<'a>(comps: impl Iterator<Item = &'a Component>, page: &PageSettings) -> f64 {
    (comps.map(|c| c.pos[1] + c.size.map_or(0.0, |s| s[1]) / 2.0).fold(0.0, f64::max) / page.grid).ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 菜单里每种画法都有名字、每种画法至少配一种来源（vcal 等加新画法时这里先红）。
    #[test]
    fn every_show_is_named_and_fits_a_source() {
        for s in view::SHOWS {
            assert!(!show_name(s).is_empty());
            assert!(view::SOURCES.iter().any(|src| src.fits(s)), "{} 没有来源能用", s.key());
        }
    }
}
