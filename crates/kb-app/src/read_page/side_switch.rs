//! 分屏读书时右侧白板左上角的「切换工作白板」钮和它弹出的选白板弹层（读书的摘录落到哪块白板）。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::Ui;

use super::{BoardTarget, ReadPage};
use crate::{board_picker::{BoardPicker, Choice, Mode}, layers};

/// 钮的点击事件 id（白板那边按它认点击，再开关弹层）。
pub const CLICK: &str = "read_side_switch";

/// 画这一钮要的外部量。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub space: kb_scene::space::Config,
    /// 主白板的区域名（`[space] default_board`）：选择器里"主地图"对的是它。
    pub main: &'a str,
    pub win: [f32; 2],
    pub dpr: f32,
    pub pointer: Option<[f32; 2]>,
    /// 读书小窗开着（右侧就不是主白板，不放这个钮）。
    pub in_window: bool,
}

impl ReadPage {
    /// 分屏读书且右侧显示主白板（未开读书小窗）时，在右侧白板左上角放「切换工作白板」按钮，避免和左栏顶条混在一起。返回弹层是否还在动。
    pub fn side_switch(&self, ui: &mut Ui, picker: &mut BoardPicker, rect: &mut Rect, c: &In) -> bool {
        let (theme, dpr, win) = (c.theme, c.dpr, c.win);
        if !self.half() || c.in_window {
            return false;
        }
        let Some((_, book_title, cur_target)) = self.reading_book() else { return false };
        let split_x = win[0] * self.split_ratio(theme.ui.read.split);
        let pad = theme.ui.page.bar_gap * dpr;
        let label = cur_target.label().to_string();
        let bs = theme.ui_style("button", &[]);
        let bh = ui.size("button")[1];
        let bw = (kb_scene::measure::width(&label, bs.title.size, bs.title.tracking) * dpr + ui.size("icon")[0] + pad * 2.5).min((win[0] - split_x - pad * 2.0).max(140.0 * dpr));
        let sw_r = [split_x + pad, pad, split_x + pad + bw, pad + bh];
        *rect = sw_r;
        let cur_choice = match &cur_target {
            BoardTarget::Book => Choice::Book,
            BoardTarget::Main => Choice::Main,
            BoardTarget::Board { id, name } => Choice::Board { id: *id, name: name.clone() },
        };
        ui.layer(layers::PAGE, |ui| ui.drop_trigger(kb_ui::id::Id::new(CLICK), sw_r, &label, picker.is_open(), false));
        picker.frame(ui, theme, dpr, win, c.pointer, c.snap, c.space, Mode::Read, &cur_choice, Some(book_title), c.main);
        picker.busy()
    }
}
