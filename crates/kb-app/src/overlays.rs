//! 盖在白板上的几页（闪卡、设置、主页、日程、收集盒、目录、阅读）：同一个小接口 `Overlay`，白板页面经 `Overlays` 这张表一处循环
//! （盖没盖着、画、事件、egui 输入框、命令线程的回答、键盘、Esc）。几页同时只开一个（`BoardPage::open` 先全收起）。
//! 每页拿同一份 `PageIn`；页要外壳做的事交回成 `Effect`，白板页面一处路由。页要去哪只交 `Effect::Go`，导航亮哪一行由外壳 `route` 定。
//! 加一页 = 写一个 `impl Overlay` + 在 `Overlays` 里登记一行（字段和 `all`）。
//! 托盘、聚焦看不在表里：它们是白板自己的工具（开着时白板照样收快捷键，盖层页开着时它们收起）。

use std::{collections::HashSet, path::Path, sync::Arc};

use kb_command::PageSettings;
use kb_domain::{Id, Snapshot, view::{Feeds, Nav}};
use kb_scene::{components::Hit, draw::Rect};
use kb_theme::Theme;
use kb_ui::{Event, Input, Layer, Ui};
use serde_json::Value;

use crate::{
    ai::AiInfo,
    board_list::BoardList,
    comps::Parsed,
    inbox_page::InboxPage,
    layers::COVER,
    ops::Request,
    page::Opens,
    page_doc::Origin,
    plan_page::PlanPage,
    read_page::ReadPage,
    recall_page::Recall,
    settings_page::SettingsPage,
};

/// 每帧借给盖层页的东西（各页只取自己要的几样）。
pub struct PageIn<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    /// 白板露出来的那块（物理像素）；win：整窗（沉浸的复习页、阅读页按它摆）。
    pub area: Rect,
    pub win: [f32; 2],
    pub input: &'a Input,
    /// 指针（拖白板时为 None，免得一路掠过的东西都亮一下）。
    pub pointer: Option<[f32; 2]>,
    pub dpr: f32,
    /// 动画时钟（秒）、墙上时间（unix 秒，到期和日期用）；系统"减少动态效果"开着时过渡一步到位。
    pub now: f64,
    pub unix: i64,
    pub reduced: bool,
    /// 知识库文件夹（阅读页找书的文件）。
    pub root: Option<&'a Path>,
    /// 视图组件的行（后台出好，views.rs）、它对应的快照版本号、自建页面的格子设置、今天（YYYY-MM-DD，views.rs 读的那一份）。
    pub feeds: &'a Feeds,
    pub feeds_rev: u64,
    /// 页面上的组件（快照换了才在后台解析，comps.rs）。
    pub comps: &'a Parsed,
    pub cfg: &'a PageSettings,
    /// 命令层的整份设置：选面板弹窗的预览按它出数，目录视图按它截卡面正文。
    pub settings: &'a Arc<kb_command::Settings>,
    /// 白板的 `[space]`（目录视图"移到…"弹层右边的预览）。
    pub space: kb_scene::space::Config,
    pub today: &'a str,
    /// AI 的状态（设置页的模型、密钥末四位）。
    pub ai: &'a AiInfo,
    /// 导入进度与出错提示（收集盒与书架共用唯一一份，任一边点掉两边同步清掉）。
    pub import: &'a crate::transfer::Phase,
    /// 有小窗开着：盖层页的单键快捷键（复习的空格、1 2 3、方向键）让路给小窗。
    pub floats: bool,
}

/// 盖层页这一帧要外壳做的事。
pub enum Effect {
    /// 发给命令线程。
    Send(Request),
    /// 在右边开一扇小窗（一张卡、或这张卡所在的白板），不离开当前页（闪卡复习的「相关」和「在白板上看」）。
    Peek(crate::float_window::Peek),
    /// 回上一页（返回钮；和 Esc 退到头同一件事，escape.rs）。
    Back,
    /// 沉浸打开一张笔记（从哪打开的，关上时回哪）。
    Open(Id, Origin),
    /// 去一个地方（白板上的一张卡、一块区域、收集盒、一本书……）：外壳 `route` 路由，导航跟着亮。
    Go(Opens),
    /// 阅读页分屏下原地切换右侧白板（不关闭当前阅读页盖层，自动适配右半区视口）。
    PanBoard(kb_domain::board::Space),
    /// 视图标题行的翻页（`Views::step`）。
    Page(Id, Nav),
    /// 视图的点亮一串（`Views::set_focus`）：（视图组件，点亮的目标）。
    Light(Id, Option<Id>),
    /// 点了表格组件的一个格子（组件、行、列）：外壳照它开输入框。
    Cell(Id, String, String),
    /// 收掉导入那一行（取消确认、点掉结果和出错；收集盒与书架共用状态，统一清回 Idle）。
    ClearImport,
    /// 导入结果的"查看"：进目录，停在"导入的资料"里装得下这些卡的那一层。
    ShowImported(std::sync::Arc<[Id]>),
    /// 目录视图：把这些实例搬到、这些还没上板的卡摆到另一块白板上，一次撤销（board_steps.rs `gather_steps`）。
    Gather(HashSet<Id>, Vec<Id>, kb_domain::board::Space),
    /// 全局状态条说一句"已…"加撤销图标（notice.rs；点撤销等于 Ctrl+Z，所以只跟在刚发出去的那一个动作后面）。
    Notice(String),
    Saved(crate::notice::Receipt),
    /// 状态条说一句，尾巴自选（失败 `Plain`、"已加入　跳过去" `Jump`；notice.rs）。
    Say(String, crate::notice::Tail),
    /// 阅读页「按摘录出卡」：展开聊天并带上这本书的全部摘录卡向 AI 提炼待收闪卡。
    BookCards { title: String, excerpts: Vec<Id> },
    /// 把松手的屏幕坐标交给外壳，用刚画好的导航和聊天栏划分目标。
    DropCards(crate::cross_drop::Source, Vec<Id>, [f32; 2]),
    /// 从收集盒往边栏 / 顶栏外拖出：掀开盖层收起收集盒，把这一叠卡交给白板托盘继续跟着手落到活白板上。
    HandOffDrag(Vec<Id>),
}

impl Effect {
    /// 点了组件里的一处（没拖）要做的事：白板和页面都走这一份（canvas.rs、user_page）。拖动的落点不在这里。
    pub fn of_hit(hit: &Hit, snap: &Snapshot) -> Option<Effect> {
        Some(match hit {
            Hit::Card(node) => Effect::Open(*node, Origin::Note),
            Hit::Set(node, props) => Effect::Send(Request::SetProps { nodes: vec![*node], props: props.clone() }),
            Hit::Answer(message, index, accept) => Effect::Send(Request::resolve((*message, *index), *accept)),
            Hit::Focus(comp) => Effect::Go(Opens::Focus(snap.components.get(comp)?.region)),
            Hit::Study(deck) => Effect::Go(Opens::Study(*deck)),
            Hit::Book(book) => Effect::Go(Opens::Book(*book)),
            Hit::Nav(view, nav) => Effect::Page(*view, *nav),
            Hit::Cell(comp, row, col) => Effect::Cell(*comp, row.clone(), col.clone()),
            Hit::Add(comp, col) => Effect::Send(crate::sheet_edit::grow(*comp, *col)),
            _ => return None,
        })
    }
}

pub trait Overlay {
    fn is_open(&self) -> bool;
    fn close(&mut self);
    /// 画在哪一层（阅读页读书时沉浸，换到编辑页那一层）。
    fn layer(&self) -> Layer {
        COVER
    }
    /// 画一帧（只在开着时调）；返回还要不要接着画。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool;
    /// 这一帧 kb-ui 的事件（摆完之后才有；只在开着时调）。
    fn handle(&mut self, events: &[Event], f: &PageIn);
    /// egui 那一趟：页上的输入框（只在开着时调）。
    fn field(&mut self, _ctx: &egui::Context, _f: &PageIn) {}
    /// 上层沉浸页打开前收口当前盖层的局部输入框（防止穿层叠画与抢焦）。
    fn blur(&mut self) {}
    /// 这一帧要外壳做的事（每帧都取，页关着时后台回来的也在里面）。
    fn take(&mut self) -> Vec<Effect>;
    /// 命令线程的只读回答（`Reply::Read`，附带单调请求标签用于代际校验）。
    fn reply(&mut self, _name: &str, _v: &Value, _tag: u64) {}
    /// Esc：页里退一步（先收这页的弹层，再退页内一级）；退了返回 true，没得退返回 false（escape.rs 接着回上一页）。
    fn back(&mut self) -> bool {
        false
    }
    /// 开着时 Ctrl+Z / Ctrl+Y 照常撤销重做（页上的改动能撤）。
    fn undo(&self) -> bool {
        false
    }
    /// Ctrl+Z 页自己先接（复习里撤上一次评分）：接了返回 true，外壳就不再发全局撤销。
    fn undo_own(&mut self) -> bool {
        false
    }
}

/// 盖层页表。字段给要拿具体类型的地方（换设置、打开一本书、托盘读收集盒的数据）；循环走 `all`。
pub struct Overlays {
    pub recall: Recall,
    pub settings: SettingsPage,
    pub plan: PlanPage,
    pub inbox: InboxPage,
    pub read: ReadPage,
    /// 白板页右上"目录"那一档（board_list/）。
    pub list: BoardList,
}

impl Overlays {
    pub fn new(read: ReadPage) -> Self {
        Overlays { recall: Recall::default(), settings: SettingsPage::default(), plan: PlanPage::default(), inbox: InboxPage::default(), read, list: BoardList::default() }
    }

    /// 读书页的返回钮与 Esc 都先退出书，再在下一帧画回同一个复习会话。
    pub(crate) fn resume_study(&mut self) {
        if self.read.from_study && !self.read.zen() {
            self.read.close();
            self.recall.open = true;
        }
    }

    /// 表里的每一页（登记在这里）。
    pub fn all(&mut self) -> [&mut dyn Overlay; 6] {
        [&mut self.recall, &mut self.settings, &mut self.plan, &mut self.inbox, &mut self.read, &mut self.list]
    }

    /// 开着的那一页（同时只开一个）。
    pub fn top(&mut self) -> Option<&mut dyn Overlay> {
        self.all().into_iter().find(|o| o.is_open())
    }
}
