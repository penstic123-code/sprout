//! 目录页的摆放：唯一的函数 `places`，输入白板露出来的那块和主题，输出每一块的矩形（物理像素，没滚动时的位置）。
//! 顶行（名字、张数、关闭）下面左右两栏：左边目录一行一行，右边卡一张张排下来。
//! 行高、卡高都是定值（卡里正文只露几行，多的截掉），所以第 i 行 / 第 i 张在哪、屏上看得到哪几个，都是除法，不用量任何一张卡。
//! 数全在主题 `[ui.list*]`；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。

use std::ops::Range;

use kb_scene::draw::Rect;
use kb_theme::Theme;

use crate::inbox_page::card::line;

#[derive(Clone, Default)]
pub struct Places {
    /// 整页（铺桌面色，挡住下面的白板）。
    pub page: Rect,
    pub name: Rect,
    pub count: Rect,
    pub close: Rect,
    /// 目录栏（滚动区）、一行高、每深一层缩进多少。
    pub dir: Rect,
    pub row_h: f32,
    pub indent: f32,
    /// 卡栏（滚动区）、卡的左右边、卡高、两张卡的间距、卡栏上下留白。
    pub stream: Rect,
    pub card_x: [f32; 2],
    pub card_h: f32,
    pub gap: f32,
    pub pad: f32,
}

/// 一张卡的高：角注行 + 标题行 + 正文几行，加上下内边距。
fn card_height(theme: &Theme, d: f32) -> f32 {
    let card = theme.ui_style("list_card", &[]);
    let meta = theme.ui_style("list_meta", &[]);
    2.0 * card.padding * d + line(&meta.title, d) + 2.0 * card.band * d + line(&card.title, d) + card.body.max_lines * line(&card.body, d)
}

pub fn places(theme: &Theme, area: Rect, d: f32) -> Places {
    let part = |p: &str| theme.ui_style(p, &[]);
    let (page, dir, stream) = (part("list_page"), part("list_dir"), part("list_stream"));
    let m = page.padding * d;
    let w = (area[2] - area[0] - 2.0 * m).min(page.size[0] * d).max(0.0);
    let (x0, x1) = ((area[0] + area[2] - w) / 2.0, (area[0] + area[2] + w) / 2.0);
    let y = area[1] + m / 2.0;
    let head = page.size[1] * d;
    let mut p = Places { page: area, ..Places::default() };
    // 顶行：名字、张数从左往右，关闭钮靠右，都在这一行里竖着居中（字的高由画的人按这一格居中）。
    let [bw, bh] = part("icon_button").size.map(|v| v * d);
    p.close = [x1 - bw, y + (head - bh) / 2.0, x1, y + (head + bh) / 2.0];
    p.name = [x0, y, p.close[0], y + head];
    p.count = p.name;
    let top = y + head + page.band * d;
    let bottom = area[3] - m / 2.0;
    p.dir = [x0, top, x0 + dir.size[0] * d, bottom];
    p.row_h = dir.size[1] * d;
    p.indent = dir.padding * d;
    p.stream = [p.dir[2] + dir.band * d, top, x1, bottom];
    let cw = (p.stream[2] - p.stream[0]).min(stream.size[0] * d);
    let cx = (p.stream[0] + p.stream[2] - cw) / 2.0;
    p.card_x = [cx, cx + cw];
    p.card_h = card_height(theme, d);
    p.gap = stream.band * d;
    p.pad = stream.padding * d;
    p
}

impl Places {
    /// 目录第 i 行（top = 目录往上滚了多少）。
    pub fn row(&self, i: usize, top: f32) -> Rect {
        let y = self.dir[1] + i as f32 * self.row_h - top;
        [self.dir[0], y, self.dir[2], y + self.row_h]
    }

    pub fn dir_content(&self, rows: usize) -> f32 {
        rows as f32 * self.row_h
    }

    /// 屏上看得到的行（下标范围）。
    pub fn rows_in(&self, top: f32, rows: usize) -> Range<usize> {
        let h = self.dir[3] - self.dir[1];
        ((top / self.row_h) as usize).min(rows)..(((top + h) / self.row_h).ceil() as usize).min(rows)
    }

    /// 卡栏第 i 张卡。
    pub fn card(&self, i: usize, top: f32) -> Rect {
        let y = self.stream[1] + self.pad + i as f32 * (self.card_h + self.gap) - top;
        [self.card_x[0], y, self.card_x[1], y + self.card_h]
    }

    pub fn stream_content(&self, cards: usize) -> f32 {
        2.0 * self.pad + (cards as f32 * (self.card_h + self.gap) - self.gap).max(0.0)
    }

    /// 屏上看得到的卡（下标范围）。
    pub fn cards_in(&self, top: f32, cards: usize) -> Range<usize> {
        let (step, h) = (self.card_h + self.gap, self.stream[3] - self.stream[1]);
        (((top - self.pad) / step).max(0.0) as usize).min(cards)..(((top + h - self.pad) / step).ceil().max(0.0) as usize).min(cards)
    }
}
