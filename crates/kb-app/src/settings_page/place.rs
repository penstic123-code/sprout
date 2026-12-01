//! 设置页的摆放（唯一的函数）：一列居中、不随窗口变宽；左边小节名，右边一块块往下排（小字、一排样张块、一行"名字 …… 值"）。
//! 数全取主题 `[ui.settings*]`，输出物理像素的矩形；画什么由 view.rs 按同一份小节表对上。

use kb_scene::draw::Rect;
use kb_theme::Theme;

use super::{Block, Ctl, Section};

/// 摆好的一块：小字和一行是一个矩形，样张块是一排矩形。
pub enum Placed {
    One(Rect),
    Tiles(Vec<Rect>),
}

pub struct SectionPlace {
    pub name: Rect,
    /// 小节上沿的细线（第一节没有）：y 和左右。
    pub line: Option<Rect>,
    pub blocks: Vec<Placed>,
}

pub struct Places {
    /// 左上的返回钮（回上一页）；标题排在它右边。
    pub back: Rect,
    pub title: Rect,
    pub sections: Vec<SectionPlace>,
    /// 整页内容的高（滚动的上限按它算）。
    pub height: f32,
}

impl Places {
    /// 往下翻了 scroll（物理像素）：所有矩形上移。
    pub fn scrolled(mut self, scroll: f32) -> Self {
        let up = |r: &mut Rect| {
            r[1] -= scroll;
            r[3] -= scroll;
        };
        up(&mut self.back);
        up(&mut self.title);
        for s in &mut self.sections {
            up(&mut s.name);
            s.line.iter_mut().for_each(up);
            for b in &mut s.blocks {
                match b {
                    Placed::One(r) => up(r),
                    Placed::Tiles(rs) => rs.iter_mut().for_each(up),
                }
            }
        }
        self
    }
}

/// area：白板露出来的那块。摆在没翻的位置，翻页由 `Places::scrolled` 平移。
pub fn places(theme: &Theme, area: Rect, d: f32, sections: &[Section]) -> Places {
    let (page, sec, row, sub, tile) = (theme.ui_style("settings", &[]), theme.ui_style("settings_section", &[]), theme.ui_style("settings_row", &[]), theme.ui_style("settings_sub", &[]), theme.ui_style("settings_tile", &[]));
    let pad = page.padding * d;
    let x0 = (area[0] + pad).max((area[0] + area[2] - page.size[0] * d) / 2.0);
    let x1 = (x0 + page.size[0] * d).min(area[2] - pad);
    let rx0 = x0 + (sec.size[0] + sec.size[1]) * d;
    let (row_h, sub_h, gap) = (page.size[1] * d, sub.size[1] * d, row.padding * d);
    let [tw, tile_h] = tile.size.map(|v| v * d);
    // 桌面那一排块高一点（`[ui.settings_desk] band`），放得下小桌面和名字。
    let desk_h = theme.ui_style("settings_desk", &[]).band * d;
    let per_line = (((x1 - rx0 + gap) / (tw + gap)).floor() as usize).max(1);

    let top = area[1] + page.lift * d;
    let [bw, bh] = theme.ui_style("round_button", &[]).size.map(|v| v * d);
    let band = page.band * d;
    let back = [x0, top + (band - bh) / 2.0, x0 + bw, top + (band + bh) / 2.0];
    let title = [back[2] + gap, top, x1, top + band];
    let mut y = title[3];
    let mut out = Vec::new();
    for (k, s) in sections.iter().enumerate() {
        let line = (k > 0).then_some([x0, y, x1, y]);
        y += sec.padding * d;
        let start = y;
        let mut after_tiles = false;
        let mut blocks = Vec::new();
        for b in &s.blocks {
            let placed = match b {
                Block::Sub(_) | Block::Row(..) => {
                    let h = if matches!(b, Block::Sub(_)) { sub_h } else { row_h };
                    // 样张块下面隔开一点再接小字或一行。
                    y += if after_tiles { if matches!(b, Block::Sub(_)) { sub.padding * d } else { gap } } else { 0.0 };
                    let r = [rx0, y, x1, y + h];
                    y += h;
                    Placed::One(r)
                }
                Block::Tiles(ctl, n) => {
                    let th = if *ctl == Ctl::Desk { desk_h } else { tile_h };
                    let rects: Vec<Rect> = (0..*n).map(|i| {
                        let (c, l) = ((i % per_line) as f32, (i / per_line) as f32);
                        let (x, ty) = (rx0 + c * (tw + gap), y + l * (th + gap));
                        [x, ty, x + tw, ty + th]
                    }).collect();
                    let lines = n.div_ceil(per_line) as f32;
                    y += lines * th + (lines - 1.0).max(0.0) * gap;
                    Placed::Tiles(rects)
                }
            };
            after_tiles = matches!(b, Block::Tiles(..));
            blocks.push(placed);
        }
        // 节名和这一节第一行对齐：第一块是一行就和它居中，否则和小字那一行。
        let first_h = if matches!(s.blocks.first(), Some(Block::Row(..))) { row_h } else { sub_h };
        out.push(SectionPlace { name: [x0, start, rx0, start + first_h], line, blocks });
        y += sec.band * d;
    }
    Places { back, title, sections: out, height: y + pad - area[1] }
}
