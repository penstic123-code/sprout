//! 调色盘（kb-ui 画）：选中卡片（或框、纸叠）时，选区下方跟着一小块，两排：上排纸色（纸白 = 清掉颜色，再是主题 [paint] papers），
//! 下排皮肤小样（第一块"自动" = 清掉皮肤，再是 [paint] skins）。当前的那块下面一道细墨线；选中的几张不一样就不标。
//! 只摆控件、把点了什么变成意图；写库是 ops.rs 的 Restyle（合并进原有覆盖、一个 batch、一次撤销）。
//! 和建议线按钮、提议框按钮共用同一份 kb-ui 状态和"鼠标在不在按钮上"的格子表（`EdgeBar::hits`），所以白板不会同时收到这一下。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_scene::{draw::Rect, Board};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Ui, id::Id as UiId};

pub enum Intent {
    /// 涂一种纸色（色板名）；None = 纸白，清掉颜色。
    Paper(Option<String>),
    /// 换皮肤；None = 自动，回到功能的默认皮肤。
    Skin(Option<String>),
}

impl Intent {
    /// 这一下要改的覆盖键。涂色 = 选色板（tint，元信息的小点跟着换墨色）+ 纸取色板的色纸（fill = "@bg"）；
    /// 色纸只写在涂过的卡上，所以树的配色、区域的色板仍然只换小点、不换纸（visual-language.md「颜色」）。
    pub fn keys(self) -> Vec<(&'static str, Option<String>)> {
        match self {
            Intent::Paper(tint) => {
                let fill = tint.is_some().then(|| "@bg".to_string());
                vec![("tint", tint), ("fill", fill)]
            }
            Intent::Skin(skin) => vec![("skin", skin)],
        }
    }
}

/// 选中的这几张现在是什么：都一样就是那个值（None = 没有覆盖），不一样就不标。
#[derive(Default)]
struct Current {
    /// 按（快照版本、选中的实例）缓存：一大片框选也只在选区或快照变了时重新解析一次覆盖。
    key: Option<(u64, Vec<Id>)>,
    paper: Option<Option<String>>,
    skin: Option<Option<String>>,
    /// 小样按哪种功能画：选中的第一张卡的功能。
    kind: String,
}

#[derive(Default)]
pub struct PaintBar {
    now: Current,
    shown: bool,
}

fn id(part: &str) -> UiId {
    UiId::new("paint_bar").part(part)
}

fn overlap(a: Rect, b: &Rect) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// 几个值都一样就是它，不一样（或一个都没有）就是 None。
fn same<T: PartialEq>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}

impl Current {
    fn refresh(&mut self, snap: &Snapshot, theme: &Theme, selected: &HashSet<Id>) {
        let mut ids: Vec<Id> = selected.iter().copied().collect();
        ids.sort();
        let key = Some((snap.rev, ids));
        if self.key == key {
            return;
        }
        self.key = key;
        let picked: Vec<_> = snap.instances.iter().filter(|i| selected.contains(&i.id)).collect();
        let patches: Vec<_> = picked.iter().map(|i| i.style.as_deref().and_then(|t| theme.parse_patch(t).ok()).unwrap_or_default()).collect();
        self.paper = same(patches.iter().map(|p| p.tint.clone()));
        self.skin = same(patches.iter().map(|p| p.skin.clone()));
        self.kind = picked.first().and_then(|i| snap.nodes.get(&i.node)).map(|n| n.kind.clone()).unwrap_or_default();
    }
}

impl PaintBar {
    /// side：聊天栏占的宽；win：窗口大小；covered：这一帧已经摆好的工具条、顶栏占的格子（压在上面就换到选区上方，再不行不摆）。
    /// 摆出去的格子记进 hits（落在上面的鼠标不给白板）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, snap: &Snapshot, selected: &HashSet<Id>, d: f32, side: f32, win: [f32; 2], covered: &[&[Rect]], hits: &mut Vec<Rect>) {
        self.shown = false;
        let Some(sel) = board.bounds(selected).filter(|_| !selected.is_empty()) else { return };
        self.now.refresh(snap, theme, selected);
        let p = &theme.paint;
        let st = theme.ui_style("paint_bar", &[]);
        let (pad, gap) = (st.padding * d, st.size[1] * d);
        let (chip, mini) = (ui.size("paint_chip"), ui.size("skin_chip"));
        let row = |n: usize, w: f32| w * n as f32 + pad * (n + 1) as f32;
        let (papers, skins) = (p.papers.len() + 1, p.skins.len() + 1);
        let w = row(papers, chip[0]).max(row(skins, mini[0]));
        let h = chip[1] + mini[1] + pad * 3.0;
        // 选区下方居中；下面放不下（出窗口、压着工具条）就放上方。左右夹在白板露出来的部分里。
        let x0 = ((sel[0] + sel[2] - w) / 2.0).clamp(side + pad, (win[0] - w - pad).max(side + pad));
        let blocked = |r: Rect| r[1] < 0.0 || r[3] > win[1] || covered.iter().any(|rs| rs.iter().any(|c| overlap(r, c)));
        let below = [x0, sel[3] + gap, x0 + w, sel[3] + gap + h];
        let above = [x0, sel[1] - gap - h, x0 + w, sel[1] - gap];
        let Some(back) = [below, above].into_iter().find(|r| !blocked(*r)) else { return };
        ui.surface(id("back"), back, "paint_bar");
        // 一排 n 块、每块 size，在底里水平居中；y 是这一排的上沿。
        let cell = |k: usize, n: usize, size: [f32; 2], y: f32| {
            let x = (back[0] + back[2] - row(n, size[0])) / 2.0 + pad + k as f32 * (size[0] + pad);
            [x, y, x + size[0], y + size[1]]
        };
        let (y_paper, y_skin) = (back[1] + pad, back[1] + pad * 2.0 + chip[1]);
        let on = |hit: bool| Flags { selected: hit, disabled: false };
        let now = &self.now;
        ui.paper_chip(id("paper:"), cell(0, papers, chip, y_paper), p.blank.0, on(now.paper == Some(None)));
        for (k, name) in p.papers.iter().enumerate() {
            let c = theme.palette[name].bg.0;
            ui.paper_chip(id(&format!("paper:{name}")), cell(k + 1, papers, chip, y_paper), c, on(now.paper.as_ref().is_some_and(|t| t.as_ref() == Some(name))));
        }
        ui.skin_chip(id("skin:"), cell(0, skins, mini, y_skin), &now.kind, None, on(now.skin == Some(None)));
        for (k, name) in p.skins.iter().enumerate() {
            ui.skin_chip(id(&format!("skin:{name}")), cell(k + 1, skins, mini, y_skin), &now.kind, Some(name), on(now.skin.as_ref().is_some_and(|s| s.as_ref() == Some(name))));
        }
        hits.push(back);
        self.shown = true;
    }

    /// 这一帧点了什么。
    pub fn handle(&self, events: &[Event], theme: &Theme) -> Option<Intent> {
        if !self.shown {
            return None;
        }
        let p = &theme.paint;
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            // 每组第一块（名字空）是清掉。
            let hit = |group: &str, names: &[String]| std::iter::once(None).chain(names.iter().map(Some)).find(|n| i == id(&format!("{group}:{}", n.map_or("", String::as_str)))).map(|n| n.cloned());
            hit("paper", &p.papers).map(Intent::Paper).or_else(|| hit("skin", &p.skins).map(Intent::Skin))
        })
    }
}
