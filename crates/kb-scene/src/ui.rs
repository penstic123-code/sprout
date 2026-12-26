//! 界面传给白板的临时状态（选中、拖动中的偏移、框选框、正在编辑谁），以及白板回给界面的编辑框位置。
//! 这些都不是数据：不进快照、不写库，松手 / 保存时才由 kb-app 发命令。

use std::collections::{HashMap, HashSet};

use kb_domain::Id;

use crate::{draw::{Color, Point, Rect}, edge_hit::EdgeKey};

pub struct Ui<'a> {
    /// 鼠标的屏幕位置（不在白板上或在拖动时为 None）。
    pub cursor: Option<Point>,
    pub selected: &'a HashSet<Id>,
    /// 套索圈中的笔迹：白板给它们垫选中光晕（ink/paint.rs `halo`）。
    pub selected_strokes: &'a HashSet<Id>,
    /// 拖动预览：这些实例按（世界单位）偏移画。拖动中是选中的卡；松手后、快照更新前是刚发出 move 的那些。
    pub drag: Option<(&'a HashSet<Id>, [f64; 2])>,
    /// 一张张单独的偏移（实例自己所在空间的局部单位）：AI 落卡、挪卡的动画（kb-app ai_motion.rs，kb-motion 走回 0）。只是画面，数据早已写好。
    pub shift: Option<&'a HashMap<Id, [f64; 2]>>,
    /// 编辑记号：框选框、手柄、对齐线、尺寸小签（marks.rs），屏幕像素。
    pub marks: crate::marks::Marks,
    /// 改大小的预览：这张卡按这个尺寸（它自己的局部单位）画；位置的挪动走 drag。
    pub size: Option<(Id, [f64; 2])>,
    pub editing: Option<Id>,
    /// 正在编辑、或刚收起编辑还没画上保存的那张卡的卡面（输入框里的字，kb-scene `Content::typing`）：这张卡按它画、按它排编辑框。
    pub typed: Option<(Id, &'a crate::content::Content)>,
    /// 聚焦（roadmap P6 包 ⑤）：这一圈实例临时摆到给定的世界坐标，其余淡出，连线只画这一圈。
    pub focus: Option<&'a Focus>,
    /// 手绘：正在画的那一笔（抬笔前只在这里）。
    pub sketch: Option<&'a Sketch>,
    /// 待确认的新主题（整理的 propose_topic）：白板在成员外面圈一个淡虚线框。
    pub proposals: &'a [Proposed],
    /// 正在从连接点拖线（鼠标按着时 cursor 是空的，终点那张卡的悬停也由它给）。
    pub link: Option<Link>,
    /// 正在给哪条线写批注：那条线只铺衬底，字由输入框打。
    pub note_edit: Option<&'a EdgeKey>,
    /// 选中的连线：高亮显示，供命名、弯线和删除。
    pub selected_edge: Option<&'a EdgeKey>,
    /// 正在拖弯哪条线和把手现在的屏幕位置（design/line-bend.md）：松手前只是预览，松手才发 bend。
    pub bend: Option<(&'a EdgeKey, Point)>,
    /// 左键现在归手绘（画笔、橡皮……）：不出连接点。
    pub ink: bool,
    /// 录音卡的波形和正在放的那一条（kb-app media_probe.rs、player.rs）。
    pub sound: crate::skins::Sounds<'a>,
    /// 视图组件的行（kb-app views.rs 后台出好的），按组件 id 取；None 或表里没有的视图只画纸和标题。
    pub views: Option<&'a kb_domain::view::Feeds>,
    /// 正拖着的视图行：（节点 id，屏幕上挪了多少）。画法把那张卡画在手底下（components BuildCx::lift）。
    pub lift: Option<(Id, Point)>,
    /// 浮条里指着的选项（ui-redesign.md「预览」）：这些实例此刻按这份覆盖画，不写库；None = 没在预览。
    pub preview: Option<&'a Preview>,
    /// 聚焦看拿起来的那张卡（kb-app focus_view.rs）：板上它的位置先空着，只记命中框（飞回原位按它）。
    pub hidden: Option<Id>,
}

/// 空白界面状态：没选中、没悬停、什么记号都没有。调用方写 `Ui { selected, ..Default::default() }`，加字段不用改各处的字面量。
impl Default for Ui<'_> {
    fn default() -> Self {
        static NONE: std::sync::LazyLock<HashSet<Id>> = std::sync::LazyLock::new(HashSet::new);
        Ui { cursor: None, selected: &NONE, selected_strokes: &NONE, drag: None, shift: None, marks: Default::default(), size: None, editing: None, typed: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, selected_edge: None, bend: None, ink: false, sound: Default::default(), views: None, lift: None, preview: None, hidden: None }
    }
}

/// 浮条的预览：实例 id → 预览时它的整份样式覆盖。`serial` 每换一份预览（含取消）加一，白板据此清样式缓存，不用每帧比内容。
#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub patches: HashMap<Id, kb_theme::NodePatch>,
    pub serial: u64,
}

/// 从连接点拖出的一条线：起点（连接点）和鼠标现在的位置，屏幕像素。
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub start: Point,
    pub to: Point,
}

/// 一条待确认的整理提议：`key` 是（消息 id，第几块），白板回报框的位置时原样带回；`members` 是要圈的卡（没有就不圈）。
#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    pub key: (Id, usize),
    pub members: Vec<Id>,
    /// 给人看的一句话（主页的待确认读它）。
    pub label: String,
    /// 哪种工具提的（主页的待确认按它换图标）。
    pub tool: String,
}

/// 聚焦的临时位置：实例 id → 当前空间的坐标。只在内存里，不写库；退出就回到快照里的位置。
#[derive(Clone, Debug, Default)]
pub struct Focus {
    pub at: HashMap<Id, [f64; 2]>,
    /// 每份新排的都不同：白板据此知道换了一圈，不用每帧比成员。用 `Focus::new` 造。
    pub serial: u64,
}

impl Focus {
    pub fn new(at: HashMap<Id, [f64; 2]>) -> Focus {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Focus { at, serial: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }
    }
}

/// 白板上左键做什么：选择（原来的手势）、画笔、贴纸、橡皮擦、套索，再加三个"放一个"的工具：卡片、文字、白板
/// （点了钮先拿在手里，在白板上点一下（没拖）才建，建完回到选取）。用哪种画笔、哪种贴纸在 Sketch 里。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InkTool {
    #[default]
    Select,
    Brush,
    Deco,
    Eraser,
    Lasso,
    Card,
    Text,
    Board,
    Sheet,
    Portal,
}

impl InkTool {
    /// 放一个的工具（卡片、文字、白板、表格、传送门）：按下走平移手势、不触发选中，只有点一下才建，建完回到选取。
    pub fn places(self) -> bool {
        matches!(self, InkTool::Card | InkTool::Text | InkTool::Board | InkTool::Sheet | InkTool::Portal)
    }
}

/// 正在画的一笔：点是世界坐标 [x, y, 压力]。橡皮擦这一笔擦到的笔迹先变淡，松手才发 erase。
/// brush 是画笔名或贴纸名（看 tool），color 是色板名或 "#rrggbb"（None = 画笔自己的颜色）。
#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pub tool: InkTool,
    pub brush: String,
    pub color: Option<String>,
    /// 粗细倍数、透明度倍数（画笔小纸的滑杆，同 Stroke 的 size / alpha）。
    pub size: Option<f32>,
    pub alpha: Option<f32>,
    pub points: Vec<[f64; 3]>,
    pub erasing: HashSet<Id>,
}

/// 一段文字该出现的位置和样子（屏幕像素）。
pub struct Slot {
    pub rect: Rect,
    pub size: f32,
    /// 行高（像素）、字距（em）：输入框排字和画的同一份，折行、行距才对得上。
    pub line: f32,
    pub tracking: f32,
    pub weight: f32,
    pub color: Color,
}

/// 编辑中的卡片：输入框盖在 title、body 两块上（卡面没排那一槽就是 None，例如自由文字没有标题）。
pub struct EditBox {
    pub card: Rect,
    pub title: Option<Slot>,
    pub body: Option<Slot>,
}
