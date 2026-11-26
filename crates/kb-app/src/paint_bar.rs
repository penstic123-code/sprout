//! 调色盘（kb-ui 画）：选中卡片时，选区下方跟着一小块。只有卡：两排，上排纸色（纸白 = 清掉颜色，再是主题 [paint] papers），
//! 下排皮肤小样（第一块"自动" = 清掉皮肤，再是 [paint] skins）。只有框（装着别的卡的实例，design/canvas-objects.md）：三排，
//! 背景（无背景、纸白、papers）、框皮肤小样（第一块是 [frame] 本身，再是 [paint] frames）、纹理两格 + 留白三格（第一格标准）。
//! 框和卡混选只出纸色一排。当前的那块下面一道细墨线；选中的几张不一样就不标。
//! 只摆控件、把点了什么变成改法（ops::Restyle）；写库是 ops.rs 的 Restyle（合并进原有覆盖、一个 batch、一次撤销）。
//! 和建议线按钮、提议框按钮摆在同一层（`layers::LINES`），占的地方登记进命中表，所以白板不会同时收到这一下。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_scene::{
    Board,
    draw::{Prim, Rect},
    miniature,
};
use kb_theme::{ColorRef, NodePatch, PatchEdit, Rgba, Theme};
use kb_ui::{Event, Flags, Ui, id::Id as UiId};

use crate::ops::Restyle;

/// 选区里是什么：决定出哪几排。
#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Cards,
    Frames,
    Mixed,
}

/// 选中的这几张现在是什么：都一样就是那个值（None = 没有覆盖），不一样就不标。
#[derive(Default)]
struct Current {
    /// 按（主题版本、快照版本）和选中的实例缓存：一大片框选也只在这些变了时重新解析一次覆盖。
    /// 选中集合直接比较（不每帧拷贝排序），变了才存一份。
    key: Option<(u64, u64)>,
    selected: HashSet<Id>,
    /// 要改的：选中的实例。
    targets: HashSet<Id>,
    mode: Mode,
    paper: Option<Option<String>>,
    skin: Option<Option<String>>,
    bare: Option<bool>,
    frame: Option<Option<String>>,
    grain: Option<Option<bool>>,
    pad: Option<Option<u8>>,
    /// 小样按哪种功能画：第一张要改的卡的功能。
    kind: String,
}

/// 皮肤小样画一次留着：按（主题版本、功能、块的物理像素大小），每块一份按原点画好的图元（第一份是"自动"）。
#[derive(Default)]
struct Minis {
    key: Option<(u64, String, [u32; 2])>,
    pics: Vec<Vec<Prim>>,
}

/// 只有框时的小样，同样画一次留着：按（主题版本、两种块的物理像素大小）。
#[derive(Default)]
struct FrameMinis {
    key: Option<(u64, [u32; 2], [u32; 2])>,
    /// 无背景那一格（一圈边线）。
    bare: Vec<Prim>,
    /// 框皮肤：第一份是 [frame] 本身，再按 [paint] frames。
    looks: Vec<Vec<Prim>>,
    /// 纹理：有纹、平。
    grain: [Vec<Prim>; 2],
    /// 留白：第一份是标准，再按 [paint] pads 后面的各档。
    pads: Vec<Vec<Prim>>,
}

#[derive(Default)]
pub struct PaintBar {
    now: Current,
    minis: Minis,
    frames: FrameMinis,
    shown: bool,
}

fn id(part: &str) -> UiId {
    UiId::new("paint_bar").part(part)
}

/// 几个值都一样就是它，不一样（或一个都没有）就是 None。
fn same<T: PartialEq>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}

/// 留白那一排的第 k 格写哪一档：第一格是标准（不写档），后面依次是设置 `[space] pads` 的下标。
fn level(k: usize) -> Option<u8> {
    k.checked_sub(1).map(|l| l as u8)
}

impl Current {
    fn refresh(&mut self, snap: &Snapshot, theme: &Theme, board: &Board, selected: &HashSet<Id>) {
        let key = Some((theme.version, snap.rev));
        if self.key == key && self.selected == *selected {
            return;
        }
        self.key = key;
        self.selected.clone_from(selected);
        // 只看选中的几张（按 id 二分），框不框读白板缓存，不扫全部实例。
        let picked: Vec<_> = selected.iter().filter_map(|&id| snap.instance(id)).collect();
        self.targets = picked.iter().map(|i| i.id).collect();
        let frames = picked.iter().filter(|i| board.is_frame(i.id)).count();
        self.mode = match frames {
            0 => Mode::Cards,
            n if n == picked.len() => Mode::Frames,
            _ => Mode::Mixed,
        };
        let patches: Vec<_> = picked.iter().map(|i| i.style.as_deref().and_then(|t| theme.parse_patch(t).ok()).unwrap_or_default()).collect();
        self.paper = same(patches.iter().map(|p| kb_theme::painted(p).map(str::to_string)));
        self.skin = same(patches.iter().map(|p| p.skin.clone()));
        self.bare = same(patches.iter().map(kb_theme::bare));
        self.frame = same(patches.iter().map(|p| p.frame.clone()));
        self.grain = same(patches.iter().map(kb_theme::grained));
        self.pad = same(picked.iter().map(|i| i.pad));
        self.kind = picked.iter().min_by_key(|i| i.id).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.kind.clone()).unwrap_or_default();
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

/// 画一份小样：给一个空的图元表，画好拿走。
fn pic(f: impl FnOnce(&mut Vec<Prim>)) -> Vec<Prim> {
    let mut out = Vec::new();
    f(&mut out);
    out
}

impl FrameMinis {
    fn refresh(&mut self, theme: &Theme, chip: [f32; 2], mini: [f32; 2], d: f32) {
        let key = Some((theme.version, chip.map(|v| v.round() as u32), mini.map(|v| v.round() as u32)));
        if self.key == key {
            return;
        }
        self.key = key;
        let (c, m) = ([0.0, 0.0, chip[0], chip[1]], [0.0, 0.0, mini[0], mini[1]]);
        // 无背景：[frame] 的线、底色透明，不写名字。
        let clear = NodePatch { fill: Some(ColorRef::Rgba(Rgba::default())), ..Default::default() };
        self.bare = pic(|o| miniature::frame(o, theme, &theme.frame_for(Some(&clear)), "", c, d, 0));
        let name = &theme.paint.sample[0];
        let looks = std::iter::once(&theme.frame).chain(theme.paint.frames.iter().map(|n| &theme.frame_looks[n]));
        self.looks = looks.enumerate().map(|(k, f)| pic(|o| miniature::frame(o, theme, f, name, m, d, k as u64))).collect();
        self.grain = [true, false].map(|on| pic(|o| miniature::grain(o, theme, on, c, d, 0)));
        self.pads = theme.paint.pads.iter().map(|&k| pic(|o| miniature::pad(o, theme, k, c, d, 0))).collect();
    }
}

impl PaintBar {
    /// 要改的实例（选中的那些）：点了一块就发给它们。
    pub fn targets(&self) -> &HashSet<Id> {
        &self.now.targets
    }

    /// side：聊天栏占的宽；win：窗口大小。被更高的层（工具条、面包屑……）压着就换到选区上方，再不行不摆。
    /// selected 传空集就是这一帧不出（拖动、树状图、聚焦时）。摆出去的底登记进命中表（落在上面的鼠标不给白板）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, snap: &Snapshot, selected: &HashSet<Id>, d: f32, side: f32, win: [f32; 2]) {
        self.shown = false;
        if selected.is_empty() {
            return;
        }
        self.now.refresh(snap, theme, board, selected);
        let Some(sel) = board.bounds(&self.now.targets) else { return };
        let p = &theme.paint;
        let st = theme.ui_style("paint_bar", &[]);
        let (pad, gap) = (st.padding * d, st.size[1] * d);
        let (chip, mini) = (ui.size("paint_chip"), ui.size("skin_chip"));
        let mode = self.now.mode;
        match mode {
            Mode::Cards => self.minis.refresh(theme, &self.now.kind, mini, d),
            Mode::Frames => self.frames.refresh(theme, chip, mini, d),
            Mode::Mixed => {}
        }
        // 每排（块数、块大小）：只有框时纸色一排前面多一格无背景，第三排是纹理两格加留白。
        let papers = p.papers.len() + 1;
        let rows: Vec<(usize, [f32; 2])> = match mode {
            Mode::Cards => vec![(papers, chip), (p.skins.len() + 1, mini)],
            Mode::Frames => vec![(papers + 1, chip), (p.frames.len() + 1, mini), (2 + p.pads.len(), chip)],
            Mode::Mixed => vec![(papers, chip)],
        };
        let row = |n: usize, w: f32| w * n as f32 + pad * (n + 1) as f32;
        let w = rows.iter().map(|&(n, s)| row(n, s[0])).fold(0.0, f32::max);
        let h = rows.iter().map(|r| r.1[1] + pad).sum::<f32>() + pad;
        // 选区下方居中；下面放不下（出窗口、压着工具条）就放上方。左右夹在白板露出来的部分里。
        let x0 = ((sel[0] + sel[2] - w) / 2.0).clamp(side + pad, (win[0] - w - pad).max(side + pad));
        let blocked = |r: Rect| r[1] < 0.0 || r[3] > win[1] || ui.covered(r);
        let below = [x0, sel[3] + gap, x0 + w, sel[3] + gap + h];
        let above = [x0, sel[1] - gap - h, x0 + w, sel[1] - gap];
        let Some(back) = [below, above].into_iter().find(|r| !blocked(*r)) else { return };
        ui.surface(id("back"), back, "paint_bar");
        // 第 r 排第 k 块的矩形：一排在底里水平居中，排和排之间、块和块之间都隔 pad。
        let cell = |r: usize, k: usize| {
            let (n, size) = rows[r];
            let y = back[1] + pad + rows[..r].iter().map(|x| x.1[1] + pad).sum::<f32>();
            let x = (back[0] + back[2] - row(n, size[0])) / 2.0 + pad + k as f32 * (size[0] + pad);
            [x, y, x + size[0], y + size[1]]
        };
        let on = |hit: bool| Flags { selected: hit, disabled: false };
        let now = &self.now;
        // 纸色一排：只有框时第一格是无背景；纸白要不是无背景才标（无背景的覆盖也没涂纸色）。
        let first = usize::from(mode == Mode::Frames);
        if mode == Mode::Frames {
            ui.skin_chip(id("bg:bare"), cell(0, 0), &self.frames.bare, on(now.bare == Some(true)));
        }
        ui.paper_chip(id("paper:"), cell(0, first), p.blank.0, on(now.paper == Some(None) && now.bare != Some(true)));
        for (k, name) in p.papers.iter().enumerate() {
            let c = theme.palette[name].get("soft").unwrap_or_default().0;
            ui.paper_chip(id(&format!("paper:{name}")), cell(0, first + k + 1), c, on(now.paper.as_ref().is_some_and(|t| t.as_ref() == Some(name))));
        }
        match mode {
            Mode::Cards => {
                let names = std::iter::once(None).chain(p.skins.iter().map(Some));
                for (k, (name, pic)) in names.zip(&self.minis.pics).enumerate() {
                    let part = format!("skin:{}", name.map_or("", String::as_str));
                    ui.skin_chip(id(&part), cell(1, k), pic, on(now.skin.as_ref() == Some(&name.cloned())));
                }
            }
            Mode::Frames => {
                let f = &self.frames;
                let names = std::iter::once(None).chain(p.frames.iter().map(Some));
                for (k, (name, pic)) in names.zip(&f.looks).enumerate() {
                    let part = format!("frame:{}", name.map_or("", String::as_str));
                    ui.skin_chip(id(&part), cell(1, k), pic, on(now.frame.as_ref() == Some(&name.cloned())));
                }
                for (k, (grain, pic)) in [true, false].into_iter().zip(&f.grain).enumerate() {
                    ui.skin_chip(id(&format!("grain:{grain}")), cell(2, k), pic, on(now.grain == Some(Some(grain))));
                }
                for (k, pic) in f.pads.iter().enumerate() {
                    ui.skin_chip(id(&format!("pad:{k}")), cell(2, 2 + k), pic, on(now.pad == Some(level(k))));
                }
            }
            Mode::Mixed => {}
        }
        ui.claim(back);
        self.shown = true;
    }

    /// 这一帧点了什么。
    pub fn handle(&self, events: &[Event], theme: &Theme) -> Option<Restyle> {
        if !self.shown {
            return None;
        }
        let p = &theme.paint;
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            // 每组第一块（名字空）是清掉。
            let hit = |group: &str, names: &[String]| std::iter::once(None).chain(names.iter().map(Some)).find(|n| i == id(&format!("{group}:{}", n.map_or("", String::as_str)))).map(|n| n.cloned());
            let edit = hit("paper", &p.papers)
                .map(PatchEdit::Paper)
                .or_else(|| hit("skin", &p.skins).map(PatchEdit::Skin))
                .or_else(|| hit("frame", &p.frames).map(PatchEdit::Frame))
                .or_else(|| (i == id("bg:bare")).then_some(PatchEdit::Bare))
                .or_else(|| [true, false].into_iter().find(|on| i == id(&format!("grain:{on}"))).map(PatchEdit::Grain));
            edit.map(Restyle::Style).or_else(|| (0..p.pads.len()).find(|k| i == id(&format!("pad:{k}"))).map(|k| Restyle::Pad(level(k))))
        })
    }
}
