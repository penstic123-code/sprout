//! 消息里嵌的白板预览：同一个 kb-scene 换一个视口，把那块区域画进预览卡的大小里。
//! 画好的图元按（区域、快照版本、主题版本、尺寸）缓存，一帧没用到的丢掉；所以静止时不重画，
//! 白板一变（版本号变了）预览跟着变。历史版本暂时画当前状态（倒放历史是 P5）。
//!
//! 没有画成纹理再贴：DrawList 还没有图片图元；预览本来就小，矢量图元直接叠进聊天栏、裁在卡片里，
//! 和白板走同一个渲染器，结果一样，少一次拷贝。

use std::{collections::{HashMap, HashSet}, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport, draw::Prim};
use kb_theme::Theme;

type Key = (Id, u64, u64, [u32; 2]);

#[derive(Default)]
pub struct Previews {
    cache: HashMap<Key, (Arc<Vec<Prim>>, bool)>,
}

impl Previews {
    /// size 是物理像素；margin 是四周留空（物理像素），bottom 是下边额外留给角标的高度。
    pub fn art(&mut self, snap: &Snapshot, theme: &Theme, region: Id, size: [f32; 2], margin: f32, bottom: f32, dpr: f64) -> Arc<Vec<Prim>> {
        let key = (region, snap.rev, theme.version, size.map(|v| v as u32));
        if let Some((art, used)) = self.cache.get_mut(&key) {
            *used = true;
            return art.clone();
        }
        let art = Arc::new(draw(snap, theme, region, size, margin, bottom, dpr));
        self.cache.insert(key, (art.clone(), true));
        art
    }

    pub fn sweep(&mut self) {
        self.cache.retain(|_, (_, used)| std::mem::take(used));
    }
}

/// 视口对准区域里所有实例的外接框，放得下为止（不超过主题的缩放范围，也不超过 max_zoom）。
pub fn fit(snap: &Snapshot, theme: &Theme, region: Id, size: [f64; 2], margin: f64, bottom: f64, dpr: f64, max_zoom: f64) -> Viewport {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for i in snap.instances.iter().filter(|i| i.region == region) {
        b = [b[0].min(i.pos[0]), b[1].min(i.pos[1]), b[2].max(i.pos[0]), b[3].max(i.pos[1])];
    }
    let empty = b[0] > b[2];
    let room = [(size[0] - 2.0 * margin).max(1.0), (size[1] - 2.0 * margin - bottom).max(1.0)];
    let zoom = if empty || (b[2] - b[0]).max(b[3] - b[1]) <= 0.0 {
        theme.view.zoom_start
    } else {
        (room[0] / (b[2] - b[0])).min(room[1] / (b[3] - b[1])) / dpr
    };
    let mut v = Viewport { pan: [0.0, 0.0], zoom: zoom.min(max_zoom).clamp(theme.view.zoom_min, theme.view.zoom_max), dpr, size };
    let center = if empty { [0.0, 0.0] } else { [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0] };
    v.center_on(center);
    // 下边让出角标的位置：内容整体往上挪一半。
    v.pan[1] -= bottom / 2.0;
    v
}

fn draw(snap: &Snapshot, theme: &Theme, region: Id, size: [f32; 2], margin: f32, bottom: f32, dpr: f64) -> Vec<Prim> {
    // 预览停在标签级以下：卡片级的字在小卡里看不清。
    let cap = theme.lod.label_to_card - theme.lod.hysteresis;
    let view = fit(snap, theme, region, size.map(f64::from), margin as f64, bottom as f64, dpr, cap);
    let none = HashSet::new();
    let ui = Ui { cursor: None, selected: &none, drag: None, marquee: None, editing: None, focus: None };
    let mut board = Board::new(theme, view.zoom);
    board.frame(snap, &view, theme, &ui, 0.0).list.items
}
