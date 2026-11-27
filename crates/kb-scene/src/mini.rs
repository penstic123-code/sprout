//! 收起的框顶上那张纸上的微缩（cover.rs 画）：框里的东西照摊开时的版面整体缩小——卡是它自己的纸色、圆角、影的小纸片，
//! 子框是它摊开时的框底，里面的卡照样摆进去，一层层往里。只是规则（摆在哪、什么纸），不画。
//! 主人 2026-11-27：收起的一叠要看得出里面是什么；子白板的预览各个缩放都一样、和摊开的白板对得上，所以是真版面，不是示意图标。
//! 版面只跟内容变，不跟缩放变：每个空间算一次存起来（board/cards.rs 和封面照同一份缓存，白板裁剪的 key 一换就清），每帧只按屏上矩形换算。

use kb_domain::Snapshot;
use kb_theme::{ColorRef, Rgba, Theme};

use crate::space::SpaceView;

/// 一个框里的微缩：`bounds` 是外框的局部单位里所有子项的外接框；`sheets` 从下往上（子框先于它里面的卡）；
/// `faces` 是直接子项的前几种不同的面色（底下露出的纸按它上色）。
pub struct Mini {
    pub bounds: [f64; 4],
    pub sheets: Vec<Sheet>,
    pub faces: Vec<Rgba>,
}

/// 一张小纸片：外框局部单位里的矩形、面色；`paper` 是卡的纸（`SpaceView::papers` 下标，取圆角、棱、影），子框是 None（平的框底）。
pub struct Sheet {
    pub rect: [f64; 4],
    pub fill: Rgba,
    pub paper: Option<u32>,
}

/// 空间 `space` 的微缩：最多 `most` 张纸片（[frame.cover] mini 的上限；一个框里几千张卡时远看每叠不出几千个图元）。
pub fn build(sp: &SpaceView, snap: &Snapshot, theme: &Theme, space: usize, faces: usize, most: usize) -> Mini {
    let mut sheets = Vec::new();
    lay(sp, snap, theme, space, [0.0, 0.0], 1.0, most, &mut sheets);
    let bounds = sheets.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, s| [b[0].min(s.rect[0]), b[1].min(s.rect[1]), b[2].max(s.rect[2]), b[3].max(s.rect[3])]);
    let mut seen: Vec<Rgba> = Vec::with_capacity(faces);
    for &c in &sp.spaces[space].children {
        let fill = face(sp, theme, c);
        if seen.len() < faces && fill.0[3] > 0.0 && !seen.contains(&fill) {
            seen.push(fill);
        }
    }
    Mini { bounds, sheets, faces: seen }
}

/// 子项 c 的面色：卡是它的纸色，子框是它摊开时的框底（区域色的 tray，没选色取 plain，同 frame.rs `fill`）。
fn face(sp: &SpaceView, theme: &Theme, c: usize) -> Rgba {
    let item = &sp.items[c];
    match item.frame {
        Some(f) => match (sp.spaces[f].tint.as_deref(), &theme.frame.fill) {
            (None, ColorRef::Slot(_)) => theme.frame.plain,
            (tint, fill) => theme.color(fill, tint),
        },
        None => sp.papers[item.paper as usize].fill,
    }
}

/// 把空间 `space` 的子项摆进外框的局部单位：局部点 q ↦ at + s ×（q − origin），同 walk.rs 摊开时的换算（子项的大小也乘 s）。
#[allow(clippy::too_many_arguments)]
fn lay(sp: &SpaceView, snap: &Snapshot, theme: &Theme, space: usize, at: [f64; 2], s: f64, most: usize, out: &mut Vec<Sheet>) {
    let origin = sp.spaces[space].origin;
    let scale = sp.config.geometry.scale;
    for &c in &sp.spaces[space].children {
        if out.len() >= most {
            return;
        }
        let item = &sp.items[c];
        let pos = snap.instances[item.inst].pos;
        let q = [at[0] + s * (pos[0] - origin[0]), at[1] + s * (pos[1] - origin[1])];
        let size = match item.frame {
            Some(_) => item.size,
            None => sp.sheet(snap, c),
        };
        let fill = face(sp, theme, c);
        if fill.0[3] <= 0.0 {
            continue;
        }
        let (hw, hh) = (size[0] * s / 2.0, size[1] * s / 2.0);
        out.push(Sheet { rect: [q[0] - hw, q[1] - hh, q[0] + hw, q[1] + hh], fill, paper: item.frame.is_none().then_some(item.paper as u32) });
        if let Some(f) = item.frame {
            lay(sp, snap, theme, f, q, s * scale, most, out);
        }
    }
}
