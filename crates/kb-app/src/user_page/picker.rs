//! 选面板的弹窗（design/views.md「主页面板」）：“加一块”和块菜单“切换内容”是同一个。居中一张纸，左边一列面板种类
//! （`assets/pages/blocks.toml`，唯一一份清单），右边用真实数据大图预览指着选中的那种，右下一颗确认钮。
//! 点纸外、Esc 关掉。这里只管选；加和换怎么写进库在 mod.rs。样子和尺寸在 `[ui.panel_picker*]`，摆放只有 `place`。
//! 预览的行在后台线程上出（一万张卡是一遍线性扫描），换了选中、快照、日期或面板原料才重出。弹层的出现和消失走全程序那一份 `Ui::pop`。

use kb_command::page_template;
use kb_domain::{Component, Id, view::{Feed, Show, Source, View}};
use kb_scene::{components::{self, BuildCx}, draw::Rect};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, geom::contains};

use crate::{background::Keyed, overlays::PageIn, panel_rows::Material};

fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("panel_picker").part(name)
}

/// 快照版本、面板原料代号、选中第几种、今天。
type Key = (u64, u64, usize, String);

struct Open {
    /// 要换内容的那一块和它现在是第几种；None = 加一块。
    target: Option<(Id, Option<usize>)>,
    sel: usize,
}

#[derive(Default)]
pub struct Picker {
    open: Option<Open>,
    /// 上一帧画出来的纸（点它外面就关）、各种类的行（截图按它点）。
    paper: Option<Rect>,
    items: Vec<Rect>,
    work: Keyed<Key, Option<Feed>>,
    asked: Option<Key>,
    shown: Option<(Key, Option<Feed>)>,
}

/// 确认了什么：换哪一块（None = 新加）、清单里第几种。
pub struct Picked {
    pub block: Option<Id>,
    pub preset: usize,
}

/// 视图看的是什么：画法和行的来源（同一种画法可以配不同来源）。
fn looks(data: &str) -> Option<(Show, Source)> {
    serde_json::from_str::<View>(data).ok().map(|v| (v.show, v.source))
}

/// 组件现在是清单里的第几种（种类相同，视图再比画法和来源）；清单里没有的（旧的“全部卡片”）是 None。
pub fn preset_of(c: &Component) -> Option<usize> {
    let mine = looks(&c.data);
    page_template::presets().iter().position(|p| p.block.kind == c.kind && (c.kind != kb_domain::view::KIND || looks(&p.block.data.to_string()) == mine))
}

/// 清单项的图标按画法和来源认；不是视图的（手填表格）是笔。
fn icon(b: &page_template::Block) -> Icon {
    match looks(&b.data.to_string()) {
        Some((_, Source::Decks)) => Icon::Cards,
        Some((_, Source::Reading)) => Icon::Book,
        Some((_, Source::Progress)) => Icon::Pick,
        Some((Show::Gallery, _)) => Icon::History,
        Some((Show::Todo, _)) => Icon::Check,
        Some((Show::Calendar, _)) => Icon::Plan,
        Some((Show::Heatmap, _)) => Icon::Focus,
        _ => Icon::Pen,
    }
}

/// 纸（在 area 里居中，放不下就收窄）、左列、右边预览台、右下确认钮。
fn place(theme: &Theme, area: Rect, d: f32) -> [Rect; 4] {
    let (paper, list) = (theme.ui_style("panel_picker", &[]), theme.ui_style("panel_picker_list", &[]));
    let (pad, gap) = (paper.padding * d, paper.band * d);
    let [w, h] = [0, 1].map(|a| (paper.size[a] * d).min(area[a + 2] - area[a] - 2.0 * pad));
    let (x, y) = ((area[0] + area[2] - w) / 2.0, (area[1] + area[3] - h) / 2.0);
    let sheet = [x, y, x + w, y + h];
    let button = list.size.map(|v| v * d);
    let left = [x + pad, y + pad, x + pad + button[0], y + h - pad];
    let ok = [x + w - pad - button[0], y + h - pad - button[1], x + w - pad, y + h - pad];
    let stage = [left[2] + gap, y + pad, x + w - pad, ok[1] - gap];
    [sheet, left, stage, ok]
}

impl Picker {
    /// 加一块。
    pub fn add(&mut self) {
        self.open = Some(Open { target: None, sel: 0 });
    }

    /// 换这一块的内容：先指着它现在那种。
    pub fn switch(&mut self, block: Id, now: Option<usize>) {
        self.open = Some(Open { target: Some((block, now)), sel: now.unwrap_or(0) });
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// 关掉；返回原来开没开着（Esc 顺序用）。
    pub fn close(&mut self) -> bool {
        self.paper = None;
        self.items.clear();
        self.open.take().is_some()
    }

    /// 开着时按下归它；落在纸外面同时关掉。
    pub fn eat(&mut self, q: Option<[f32; 2]>) {
        if let (Some(paper), Some(q)) = (self.paper, q)
            && !contains(paper, q)
        {
            self.close();
        }
    }

    /// 上一帧第 i 种那一行（截图按它点）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn item_rect(&self, i: usize) -> Option<Rect> {
        self.items.get(i).copied()
    }

    /// 预览还在后台出着。
    pub fn pending(&self) -> bool {
        self.open.is_some() && self.shown.as_ref().map(|(k, _)| k) != self.asked.as_ref()
    }

    /// 画一帧；返回还要不要接着画（等后台的预览）。
    pub fn frame(&mut self, ui: &mut Ui, f: &PageIn, material: &Material) -> bool {
        let Some(open) = &self.open else { return false };
        let (theme, d, sel, target) = (f.theme, f.dpr, open.sel, open.target);
        let presets = page_template::presets();
        let [sheet, left, stage, ok] = place(theme, f.area, d);
        ui.pop(id("pop"), Some((f.area, "tree_veil")), |ui| {
            ui.claim(f.area);
            ui.surface(id("paper"), sheet, "panel_picker");
            let row = theme.ui_style("board_item", &[]).size[1] * d;
            self.items.clear();
            for (i, p) in presets.iter().enumerate() {
                let top = left[1] + i as f32 * row;
                let r = [left[0], top, left[2], top + row];
                ui.button_as(id("kind").child(i), r, Some(icon(&p.block)), &p.name, "board_item", Flags { selected: i == sel, disabled: false });
                self.items.push(r);
            }
            ui.surface(id("stage"), stage, "panel_picker_stage");
            self.preview(ui, f, material, sel, stage);
            let words = if target.is_some() { "换成这个" } else { "加上" };
            // 换成现在这种没有意义：钮灰着。
            let same = target.is_some_and(|(_, now)| now == Some(sel));
            ui.button(id("ok"), ok, Some(if target.is_some() { Icon::Swap } else { Icon::Plus }), words, Flags { selected: false, disabled: same });
            sheet
        });
        self.paper = Some(sheet);
        self.pending()
    }

    /// 选中那种照它加出来的样子画在预览台中间：和页面上同一个组件、同一份数据，按台子大小等比放。
    fn preview(&mut self, ui: &mut Ui, f: &PageIn, material: &Material, sel: usize, stage: Rect) {
        let Some(preset) = page_template::presets().get(sel) else { return };
        let Ok(c) = page_template::component(&preset.block, [0.0, 0.0], Id(0), f.cfg) else { return };
        let key: Key = (f.snap.rev, material.serial, sel, f.today.to_string());
        if self.asked.as_ref() != Some(&key) {
            self.asked = Some(key.clone());
            let view = (c.kind == kb_domain::view::KIND).then(|| serde_json::from_str::<View>(&c.data).ok()).flatten();
            let (snap, settings, today, material) = (f.snap.clone(), f.settings.clone(), f.today.to_string(), material.clone());
            self.work.submit(key.clone(), move || view.and_then(|v| crate::views::one(&snap, &v, &settings, &today, &material.given(&snap, Default::default()))));
        }
        if let Some(mut feed) = self.work.take(&key) {
            if let Some(feed) = &mut feed {
                crate::views::tint(feed, f.snap, f.theme);
            }
            self.shown = Some((key.clone(), feed));
        }
        let (Some((shown, feed)), Some(comp), Some(size)) = (&self.shown, components::parse(&c.kind, &c.data), c.size) else { return };
        if shown != &key {
            return;
        }
        let st = f.theme.ui_style("panel_picker_stage", &[]);
        let (pad, d) = (st.padding * f.dpr, f.dpr);
        let [nw, nh] = size.map(|v| v as f32);
        let k = ((stage[2] - stage[0] - 2.0 * pad) / nw).min((stage[3] - stage[1] - 2.0 * pad) / nh).min(st.band * d).max(0.0);
        let (cx, cy) = ((stage[0] + stage[2]) / 2.0, (stage[1] + stage[3]) / 2.0);
        let rect = [cx - nw * k / 2.0, cy - nh * k / 2.0, cx + nw * k / 2.0, cy + nh * k / 2.0];
        let cx = BuildCx { theme: f.theme, rect, k, dpr: d, seed: Id(sel as u128 + 1).seed(), id: Id(0), snap: None, feed: feed.as_ref(), lift: None, grip: false, leave: &[], pointer: None, reserve: 0.0 };
        let (mut out, mut hits) = (Vec::new(), Vec::new());
        comp.paint(&cx, &mut out, &mut hits);
        ui.prims(out);
    }

    /// 这一帧的点击：点种类换预览；点确认就收起并交出选了什么。
    pub fn handle(&mut self, events: &[Event]) -> Option<Picked> {
        self.paper?;
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            let open = self.open.as_mut()?;
            if let Some(n) = (0..self.items.len()).find(|n| i == id("kind").child(*n)) {
                open.sel = n;
            } else if i == id("ok") {
                let picked = Picked { block: open.target.map(|t| t.0), preset: open.sel };
                self.close();
                return Some(picked);
            }
        }
        None
    }
}
