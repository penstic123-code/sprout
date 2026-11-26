//! 组件注册表（design/extending.md）：加一种组件 = 新建 `components/<名>.rs` + 在 ALL 里加一行 + 主题加 `[component.<名>]`。
//! 数据是 kb-domain `Component::data` 的 JSON 文本；这里只管画。AI 读的概要在 kb-domain 那种组件的规则里
//! （命令层不依赖 kb-scene）。

use kb_theme::Theme;

use kb_domain::{view::Feed, Id};

use crate::draw::{Prim, Rect};

pub mod progress;
pub mod relation_board;
pub mod sheet;
pub mod view;

/// 画一个组件需要知道的：主题、在屏幕上的矩形、尺寸单位（一个主题单位是几个屏幕像素）。
pub struct BuildCx<'a> {
    pub theme: &'a Theme,
    pub rect: Rect,
    pub k: f32,
    pub dpr: f32,
    /// 铅笔纹路的种子（取组件 id），缩放、拖动时不闪。
    pub seed: u64,
    /// 这个组件的 id：表格组件的落点要带它（点格子 = 改它的格子）。
    pub id: Id,
    /// 后台算好的行（视图组件，kb-app views.rs），只读；还没算好、或这种组件不要行时是 None（视图只画纸和标题）。
    pub feed: Option<&'a Feed>,
    /// 正拖着的视图行（节点 id，屏幕上挪了多少）：画法把那张卡画在挪过去的地方、浮起来（kb-app 的行拖动，design/views.md）。
    pub lift: Option<(Id, [f32; 2])>,
    /// 拖的是行的底边（周历事件拉长结束时间），不是整行：画法把那一行的底画在挪过去的地方。
    pub grip: bool,
    /// 点了确认 / 不要、正往右淡出的待确认行：（消息 id、第几块、走了多少 0–1）。
    pub leave: &'a [(Id, usize, f32)],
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
    /// 连续的落点（四象限）：松手处在 area（屏幕矩形）里的横、竖比例（0–1，向右、向上变大）写成这两个属性，
    /// 连同前面那几个固定的；落在报的矩形里、area 外的收到 area 边上。不吸附。
    Plane(Vec<(String, String)>, [String; 2], Rect),
    /// 拖着卡在这里松手 = 挂到这张卡（节点 id）下面（目标树、规划页的中期目标；kb-app 发 reparent）。
    Parent(Id),
    /// 点它就确认（true）或拒绝（false）一条待确认的整理提议（消息 id、第几块）：主页的待确认（kb-app 发 accept / decline，只有用户本人点得到）。
    Answer(Id, usize, bool),
    /// 点它就聚焦这个组件（进度行：组件 id，kb-app 带去它所在的白板）。
    Focus(Id),
    /// 行的底边把手（周历事件，节点 id）：按住拖 = 改这张卡的结束时间，松手的落点同 `Slots`。
    Grip(Id),
    /// 时间格子（周历）：拖着没有时间的卡在这里松手，写成指针处的日期和时刻（开始、结束两个属性）。
    Slots(view::Slots),
    /// 日历、时间线标题行的翻页钮：点它翻日期窗口（界面状态，kb-app `Views::step`，不写库）。
    Nav(kb_domain::view::Nav),
    /// 表格组件的一个格子（组件 id、行 key、列 key）：点它就在格子上打字。
    Cell(Id, String, String),
    /// 表格组件边上的加行、加列（组件 id）。
    AddRow(Id),
    AddCol(Id),
}

impl Hit {
    /// 拖着卡在 p（屏幕像素）松手要写的属性。不收卡的那几种是 None。
    pub fn drop_props(&self, p: [f32; 2]) -> Option<Vec<(String, String)>> {
        match self {
            Hit::Drop(props) => Some(props.clone()),
            Hit::Plane(base, [u, v], area) => {
                let t = |a: f32, lo: f32, hi: f32| if hi > lo { ((a - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.5 };
                let num = |x: f32| format!("{x:.2}");
                let mut out = base.clone();
                out.push((u.clone(), num(t(p[0], area[0], area[2]))));
                out.push((v.clone(), num(1.0 - t(p[1], area[1], area[3]))));
                Some(out)
            }
            Hit::Slots(s) => Some(s.props(p)),
            Hit::Card(_) | Hit::Set(..) | Hit::Parent(_) | Hit::Answer(..) | Hit::Grip(_) | Hit::Focus(_) | Hit::Nav(_) | Hit::Cell(..) | Hit::AddRow(_) | Hit::AddCol(_) => None,
        }
    }
}

/// 屏幕点 p 下的那几处（后报的压在上面，所以从后往前）：白板、页面都按它找落点，规则只有这一份。
pub fn hits_at(hits: &[(Rect, Hit)], p: [f32; 2]) -> impl Iterator<Item = &(Rect, Hit)> {
    hits.iter().rev().filter(move |(r, _)| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3])
}

/// 拖着卡在 p 松手要写的属性：点下最上面那处收卡的地方（压在上面的行、方框不挡）；四象限按落点算。
pub fn drop_in(hits: &[(Rect, Hit)], p: [f32; 2]) -> Option<Vec<(String, String)>> {
    hits_at(hits, p).find_map(|(_, h)| h.drop_props(p))
}

/// 拖着卡在 p 松手要挂到哪张卡下面（`Hit::Parent`）；压在上面的卡、方框不挡。
pub fn parent_in(hits: &[(Rect, Hit)], p: [f32; 2]) -> Option<Id> {
    hits_at(hits, p).find_map(|(_, h)| match h {
        Hit::Parent(id) => Some(*id),
        _ => None,
    })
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

pub const ALL: &[&dyn Component] = &[&progress::ProgressCard, &relation_board::RelationBoardCard, &sheet::SheetCard, &view::ViewCard];

pub fn find(kind: &str) -> Option<&'static dyn Component> {
    ALL.iter().copied().find(|c| c.kind() == kind)
}
