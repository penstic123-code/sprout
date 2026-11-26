//! 组件注册表（design/extending.md）：加一种组件 = 新建 `components/<名>.rs` + 在 ALL 里加一行 + 主题加 `[component.<名>]`。
//! 数据是 kb-domain `Component::data` 的 JSON 文本；这里只管画。AI 读的概要在 kb-domain 那种组件的规则里
//! （命令层不依赖 kb-scene）。

use kb_theme::Theme;

use kb_domain::{view::Feed, Id};

use crate::draw::{Prim, Rect};

pub mod progress;
pub mod relation_board;
pub mod view;

/// 画一个组件需要知道的：主题、在屏幕上的矩形、尺寸单位（一个主题单位是几个屏幕像素）。
pub struct BuildCx<'a> {
    pub theme: &'a Theme,
    pub rect: Rect,
    pub k: f32,
    pub dpr: f32,
    /// 铅笔纹路的种子（取组件 id），缩放、拖动时不闪。
    pub seed: u64,
    /// 后台算好的行（视图组件，kb-app views.rs），只读；还没算好、或这种组件不要行时是 None（视图只画纸和标题）。
    pub feed: Option<&'a Feed>,
}

/// 组件里点得到、放得下的地方（design/views.md「一个组件，两个地方」）。属性名都是卡上真实的名字，值是 frontmatter 的写法。
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// 引用了一张卡（节点 id）：点它就聚焦那张卡。
    Card(Id),
    /// 点它就给这张卡写这些属性（列表的方框 → done、表格里的是非格）。
    Set(Id, Vec<(String, String)>),
    /// 拖着卡在这里松手，拖着的卡写这些属性（哪一格、哪一天对应什么值由画法报）。
    Drop(Vec<(String, String)>),
}

pub trait Component: Sync {
    fn kind(&self) -> &'static str;
    /// 默认占多大（主题单位：白板上是世界单位，聊天里是逻辑像素）；可以看数据（视图按画法取不同的默认大小）。
    /// 组件自己存了大小（`Component::size`）就用存的。
    fn size(&self, data: &str, theme: &Theme) -> [f32; 2];
    fn build(&self, data: &str, cx: &BuildCx, out: &mut Vec<Prim>);
    /// 点得到、放得下的地方：屏幕矩形 + 是什么，后报的压在上面。默认没有。
    fn hits(&self, _data: &str, _cx: &BuildCx) -> Vec<(Rect, Hit)> {
        Vec::new()
    }
}

pub const ALL: &[&dyn Component] = &[&progress::ProgressCard, &relation_board::RelationBoardCard, &view::ViewCard];

pub fn find(kind: &str) -> Option<&'static dyn Component> {
    ALL.iter().copied().find(|c| c.kind() == kind)
}
