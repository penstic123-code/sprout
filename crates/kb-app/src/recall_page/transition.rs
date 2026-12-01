//! 首页右栏换卡包 / 换时间档的过渡：旧卡原地淡出，新卡从右侧滑入并淡入。
//! 进度来自 kb-motion（[motion] 的 switch），滑多远、裁剪框放多大在 [recall.home]；这里只记“换了没有”和两叠画好的图元。

use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;

use super::{data::{DeckKey, Within}, floats};

#[derive(Default)]
pub struct Switch {
    /// 上一次画的是哪一包、哪一档；变了就开始一次过渡。
    shown: (DeckKey, Within),
    /// 每次过渡用新的轨道（`drive_from` 只在新 key 上从起点出发）。
    serial: u64,
    running: bool,
    /// 上一帧画好的新卡（拖着卡时不记，免得把空位淡出来）和正在淡出的旧卡。
    last: Vec<Prim>,
    fading: Vec<Prim>,
    motion: Motion<f32>,
}

impl Switch {
    /// 这一帧右栏的卡：key 变了就把上一叠当旧卡淡出；`clip` 是卡能出现的范围（物理像素）。
    /// 返回（要画的图元，过渡还在跑吗）。
    pub fn play(&mut self, theme: &Theme, key: (DeckKey, Within), cur: Vec<Prim>, dragging: bool, clip: Rect, now: f64, d: f32) -> (Vec<Prim>, bool) {
        if key != self.shown {
            self.fading = std::mem::take(&mut self.last);
            self.shown = key;
            self.serial += 1;
            self.running = true;
        }
        if !dragging {
            self.last = cur.clone();
        }
        let mut t = 1.0;
        if self.running {
            t = self.motion.drive_from(kb_ui::Id::new("recall_switch").child(self.serial as usize).0, 0.0, 1.0, theme.transition("switch"), now);
            self.running = t < 1.0;
        }
        if !self.running || (self.fading.is_empty() && cur.is_empty()) {
            self.fading.clear();
            return (cur, self.motion.sweep());
        }
        let slide = theme.recall.home.slide * d;
        let mut out = Vec::new();
        // 旧卡原地淡出；新卡右移量由 slide 收敛到 0，同步淡入。
        floats::push_layer(&self.fading, clip, 0.0, 1.0 - t, &mut out);
        floats::push_layer(&cur, clip, (1.0 - t) * slide, t, &mut out);
        self.motion.sweep();
        (out, true)
    }
}
