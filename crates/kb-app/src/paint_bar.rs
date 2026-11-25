//! 调色盘（kb-ui 画）：选中卡片时，选区下方跟着一小块，两排：上排纸色（纸白 = 清掉颜色，再是主题 [paint] papers），
//! 下排皮肤小样（第一块"自动" = 清掉皮肤，再是 [paint] skins）。当前的那块下面一道细墨线；选中的几张不一样就不标。
//! 框（装着别的卡的实例）不算：框的画法（frame.rs）现在不读实例覆盖，涂了看不出来，所以选区里的框跳过，只剩框就不出。
//! 只摆控件、把点了什么变成改法（kb_theme::PatchEdit）；写库是 ops.rs 的 Restyle（合并进原有覆盖、一个 batch、一次撤销）。
//! 和建议线按钮、提议框按钮共用同一份 kb-ui 状态和"鼠标在不在按钮上"的格子表（`EdgeBar::hits`），所以白板不会同时收到这一下。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_scene::{
    Board,
    draw::{Prim, Rect},
    miniature,
};
use kb_theme::{PatchEdit, Theme};
use kb_ui::{Event, Flags, Ui, id::Id as UiId};

/// 选中的这几张现在是什么：都一样就是那个值（None = 没有覆盖），不一样就不标。
#[derive(Default)]
struct Current {
    /// 按（主题版本、快照版本、选中的实例）缓存：一大片框选也只在这三样变了时重新解析一次覆盖。
    key: Option<(u64, u64, Vec<Id>)>,
    /// 要改的：选中的里面不是框的那些。
    targets: HashSet<Id>,
    paper: Option<Option<String>>,
    skin: Option<Option<String>>,
    /// 小样按哪种功能画：第一张要改的卡的功能。
    kind: String,
}

/// 皮肤小样画一次留着：按（主题版本、功能、块的物理像素大小），每块一份按原点画好的图元（第一份是"自动"）。
#[derive(Default)]
struct Minis {
    key: Option<(u64, String, [u32; 2])>,
    pics: Vec<Vec<Prim>>,
}

#[derive(Default)]
pub struct PaintBar {
    now: Current,
    minis: Minis,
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
        let key = Some((theme.version, snap.rev, ids));
        if self.key == key {
            return;
        }
        self.key = key;
        let frames: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
        let picked: Vec<_> = snap.instances.iter().filter(|i| selected.contains(&i.id) && !frames.contains(&i.id)).collect();
        self.targets = picked.iter().map(|i| i.id).collect();
        let patches: Vec<_> = picked.iter().map(|i| i.style.as_deref().and_then(|t| theme.parse_patch(t).ok()).unwrap_or_default()).collect();
        self.paper = same(patches.iter().map(|p| kb_theme::painted(p).map(str::to_string)));
        self.skin = same(patches.iter().map(|p| p.skin.clone()));
        self.kind = picked.first().and_then(|i| snap.nodes.get(&i.node)).map(|n| n.kind.clone()).unwrap_or_default();
    }
}

impl Minis {
    fn refresh(&mut self, theme: &Theme, kind: &str, size: [f32; 2], d: f32) {
        let key = Some((theme.version, kind.to_string(), size.map(|v| v.round() as u32)));
        if self.key == key {
            return;
        }
        self.key = key;
        let skins = std::iter::once(None).chain(theme.paint.skins.iter().map(|s| Some(s.as_str())));
        self.pics = skins
            .enumerate()
            .map(|(k, skin)| {
                let mut out = Vec::new();
                miniature::paint(&mut out, theme, kind, skin, [0.0, 0.0, size[0], size[1]], d, k as u64);
                out
            })
            .collect();
    }
}

impl PaintBar {
    /// 要改的实例（选中的里面不是框的那些）：点了一块就发给它们。
    pub fn targets(&self) -> &HashSet<Id> {
        &self.now.targets
    }

    /// side：聊天栏占的宽；win：窗口大小；covered：这一帧已经摆好的工具条、顶栏占的格子（压在上面就换到选区上方，再不行不摆）。
    /// selected 传空集就是这一帧不出（拖动、树状图、聚焦时）。摆出去的格子记进 hits（落在上面的鼠标不给白板）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, snap: &Snapshot, selected: &HashSet<Id>, d: f32, side: f32, win: [f32; 2], covered: &[&[Rect]], hits: &mut Vec<Rect>) {
        self.shown = false;
        if selected.is_empty() {
            return;
        }
        self.now.refresh(snap, theme, selected);
        let Some(sel) = board.bounds(&self.now.targets) else { return };
        let p = &theme.paint;
        let st = theme.ui_style("paint_bar", &[]);
        let (pad, gap) = (st.padding * d, st.size[1] * d);
        let (chip, mini) = (ui.size("paint_chip"), ui.size("skin_chip"));
        self.minis.refresh(theme, &self.now.kind, mini, d);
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
        let names = std::iter::once(None).chain(p.skins.iter().map(Some));
        for (k, (name, pic)) in names.zip(&self.minis.pics).enumerate() {
            let part = format!("skin:{}", name.map_or("", String::as_str));
            ui.skin_chip(id(&part), cell(k, skins, mini, y_skin), pic, on(now.skin.as_ref() == Some(&name.cloned())));
        }
        hits.push(back);
        self.shown = true;
    }

    /// 这一帧点了什么。
    pub fn handle(&self, events: &[Event], theme: &Theme) -> Option<PatchEdit> {
        if !self.shown {
            return None;
        }
        let p = &theme.paint;
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            // 每组第一块（名字空）是清掉。
            let hit = |group: &str, names: &[String]| std::iter::once(None).chain(names.iter().map(Some)).find(|n| i == id(&format!("{group}:{}", n.map_or("", String::as_str)))).map(|n| n.cloned());
            hit("paper", &p.papers).map(PatchEdit::Paper).or_else(|| hit("skin", &p.skins).map(PatchEdit::Skin))
        })
    }
}
