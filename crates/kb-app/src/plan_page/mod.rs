//! 日程页（导航的"日程"，design/views.md「目标层级」、restyle-v3.md 第 5 节主人定的摆法）：上面两栏长期目标 | 中期目标，
//! 下面四象限或周历；盖住白板露出来的那块（同主页，聊天面板留着）。页面是 `plan` 模板建的一张系统页（assets/pages/plan.toml），
//! 画块、摆放、拖卡、落点都走 `UserPages::fixed("plan")`（user_page/，同主页那一个循环，只是版面固定、拖的是卡不是块）。
//! 这里只剩日程自己的三件事：
//! - 顶行右边两档开关（四象限 / 本周）：切到哪档就藏掉另一档的块（`UserPages::hide`，按画法认）。
//! - 点亮一串：块按位置排成一串，前面的看板栏各是一级，其余（四象限、周历、待安排）合成最后一级；点第 i 级的一张目标卡，
//!   下一级只亮挂在它下面的（`Views::set_focus`），再往下的选择清掉；再点一次同一张取消。点最后一级的卡是点开它。
//! - 拖卡换父、落点由 `UserPages` 按组件报的落点认（kb-scene `components::parent_in` / `drop_in`）。

use kb_command::PageSettings;
use kb_domain::{view::{Feeds, Show, View}, Component, Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui};

use crate::{
    ops::Request,
    user_page::{In as PageIn, UserPages},
};

/// 页面里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("plan_page").part(name)
}

/// 顶行右边两档。
const MODES: [&str; 2] = ["四象限", "本周"];

/// 每帧借给页面的东西。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Snapshot,
    /// 白板露出来的那块（物理像素）。
    pub area: Rect,
    pub input: &'a Input,
    pub dpr: f32,
    /// 视图组件的行（后台出好，views.rs）。
    pub feeds: &'a Feeds,
    pub cfg: &'a PageSettings,
    /// 今天（YYYY-MM-DD，views.rs 读的那一份）。
    pub today: &'a str,
    /// 动画时钟（秒）和"减少动态效果"：交给里面的页面（UserPages）。
    pub now: f64,
    pub reduced: bool,
}

pub struct PlanPage {
    pub open: bool,
    pages: UserPages,
    /// 本周档。
    week: bool,
    /// 每个看板栏里点中的目标（下标 i 的选择点亮第 i + 1 级）。
    picked: Vec<Option<Id>>,
    /// 要交给 `Views::set_focus` 的（视图组件 id, 点亮的目标）。
    focus: Vec<(Id, Option<Id>)>,
    /// 顶行开关的矩形。
    mode_at: Option<Rect>,
    /// 点了最后一级里的一张卡：白板页面沉浸打开它。
    opened: Option<Id>,
}

impl Default for PlanPage {
    fn default() -> Self {
        Self { open: false, pages: UserPages::fixed("plan"), week: false, picked: Vec::new(), focus: Vec::new(), mode_at: None, opened: None }
    }
}

fn show_of(c: &Component) -> Option<Show> {
    serde_json::from_str::<View>(&c.data).ok().map(|v| v.show)
}

impl PlanPage {
    /// 导航的"日程"。
    pub fn show(&mut self) {
        self.open = true;
        self.pages.show_home();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pages.close();
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        self.pages.take_requests()
    }

    pub fn take_paged(&mut self) -> Vec<(Id, kb_domain::view::Nav)> {
        self.pages.take_paged()
    }

    pub fn take_focus(&mut self) -> Vec<(Id, Option<Id>)> {
        std::mem::take(&mut self.focus)
    }

    pub fn take_opened(&mut self) -> Option<Id> {
        self.opened.take()
    }

    /// 上一帧画出来的卡 node 的屏幕矩形（截图按它指）。
    pub fn card(&self, node: Id) -> Option<Rect> {
        self.pages.card(node)
    }

    /// 上一帧顶行开关的屏幕矩形（截图按它指）。
    pub fn mode_rect(&self) -> Option<Rect> {
        self.mode_at
    }

    /// 画一帧；返回还要不要接着画（拖着时每帧都画）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        self.pages.hide = if self.week { vec![Show::Matrix] } else { vec![Show::Calendar, Show::Todo] };
        let (week, mode_at) = (self.week, &mut self.mode_at);
        let page = PageIn { theme: f.theme, snap: f.snap, area: f.area, input: f.input, dpr: f.dpr, feeds: f.feeds, cfg: f.cfg, today: f.today, now: f.now, reduced: f.reduced };
        let busy = self.pages.frame_with(ui, &page, |ui, head| {
            // 顶行右边两档（页名由 UserPages 画在左边）。
            let mid = (head[1] + head[3]) / 2.0;
            let s = f.theme.ui_style("plan_switch", &[]).size.map(|v| v * f.dpr);
            let at = [head[2] - s[0], mid - s[1] / 2.0, head[2], mid + s[1] / 2.0];
            ui.segmented(id("mode"), at, &MODES, usize::from(week));
            *mode_at = Some(at);
        });
        if let Some((block, node)) = self.pages.take_clicked() {
            self.click(f.snap, block, node);
        }
        busy
    }

    /// 页面上的块，按位置排（先上后下、同行先左后右）：点亮一串按这个顺序。
    fn chain(snap: &Snapshot) -> Vec<&Component> {
        let Some(region) = snap.page_from("plan") else { return Vec::new() };
        let mut comps: Vec<&Component> = snap.components.values().filter(|c| c.region == region.id).collect();
        comps.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])));
        comps
    }

    /// 没拖：最后一级的卡点开；看板栏里点中一张目标，下一级只亮它下面的。藏着的那档的块也一起设，切过去就是对的。
    fn click(&mut self, snap: &Snapshot, block: Id, node: Id) {
        let chain = Self::chain(snap);
        let goals = chain.iter().filter(|c| show_of(c) == Some(Show::Board)).count();
        let Some(at) = chain.iter().position(|c| c.id == block) else { return };
        if at >= goals {
            self.opened = Some(node);
            return;
        }
        self.picked.resize(goals, None);
        let slot = &mut self.picked[at];
        *slot = if *slot == Some(node) { None } else { Some(node) };
        self.picked[at + 1..].fill(None);
        self.focus = chain.iter().enumerate().skip(1).map(|(j, c)| (c.id, self.picked[j.min(goals) - 1])).collect();
    }

    /// 这一帧的控件事件：顶行的两档。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            if let Event::Picked(i, n) = *e
                && i == id("mode")
            {
                self.week = n == 1;
            }
        }
    }
}
