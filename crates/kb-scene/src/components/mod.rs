//! 组件注册表（design/extending.md）：加一种组件 = 新建 `components/<名>.rs` + 在 ALL 里加一行 + 主题加 `[component.<名>]`。
//! 数据是 kb-domain `Component::data` 的 JSON 文本；这里只管画。AI 读的概要在 kb-domain 那种组件的规则里
//! （命令层不依赖 kb-scene）。

use kb_theme::Theme;

use kb_domain::Id;

use crate::draw::{Prim, Rect};

pub mod progress;
pub mod relation_board;

/// 画一个组件需要知道的：主题、在屏幕上的矩形、尺寸单位（一个主题单位是几个屏幕像素）。
pub struct BuildCx<'a> {
    pub theme: &'a Theme,
    pub rect: Rect,
    pub k: f32,
    pub dpr: f32,
    /// 铅笔纹路的种子（取组件 id），缩放、拖动时不闪。
    pub seed: u64,
}

pub trait Component: Sync {
    fn kind(&self) -> &'static str;
    /// 占多大（主题单位：白板上是世界单位，聊天里是逻辑像素）。
    fn size(&self, theme: &Theme) -> [f32; 2];
    fn build(&self, data: &str, cx: &BuildCx, out: &mut Vec<Prim>);
    /// 里面引用了白板上的卡的地方：屏幕矩形 + 节点 id。点它就聚焦那张卡。默认没有。
    fn hits(&self, _data: &str, _cx: &BuildCx) -> Vec<(Rect, Id)> {
        Vec::new()
    }
}

pub const ALL: &[&dyn Component] = &[&progress::ProgressCard, &relation_board::RelationBoardCard];

pub fn find(kind: &str) -> Option<&'static dyn Component> {
    ALL.iter().copied().find(|c| c.kind() == kind)
}
