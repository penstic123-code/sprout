//! 目录视图的摆放（只算矩形，不画）：右上"白板 | 目录"（和白板档同一个位置）、它左边放批量操作的那一行、
//! 左边的白板树、右边分节的卡流。卡等大排成格子，高度不用量就知道，几千张也只算看得见的。数全在主题 `[ui.board_list*]`。

use std::ops::Range;

use kb_scene::draw::Rect;
use kb_theme::Theme;

/// 右上"白板 | 目录"：贴白板露出来那块的右上角，和面包屑同一行（`[ui.board_bar]`）。白板档、目录档都用它。
pub fn switch_rect(theme: &Theme, area: Rect, d: f32) -> Rect {
    let (bar, s) = (theme.ui_style("board_bar", &[]), theme.ui_style("board_list_switch", &[]));
    let gap = bar.padding * d;
    let [w, h] = s.size.map(|v| v * d);
    let top = area[1] + gap + (bar.size[1] * d - h) / 2.0;
    [area[2] - gap - w, top, area[2] - gap, top + h]
}

pub struct Places {
    /// 批量操作那一行（和切换钮同一行，从卡流左缘到切换钮前）。
    pub acts: Rect,
    pub tree: Rect,
    pub flow: Rect,
}

pub fn places(theme: &Theme, area: Rect, d: f32) -> Places {
    let page = theme.ui_style("board_list", &[]);
    let (pad, tree_w) = (page.padding * d, page.size[0] * d);
    let switch = switch_rect(theme, area, d);
    let top = switch[3] + page.band * d;
    let tree = [area[0] + pad / 2.0, top, area[0] + pad / 2.0 + tree_w, area[3] - pad / 2.0];
    let x = tree[2] + pad / 2.0;
    Places { acts: [x + page.band * d, switch[1], switch[0] - pad / 2.0, switch[3]], tree, flow: [x, top, area[2] - pad / 2.0, area[3]] }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// 第几节的节头。
    Head(usize),
    /// 第几节里的一排卡（节里第几到第几张）。
    Cards(usize, Range<usize>),
}

pub struct Flow {
    /// （内容坐标里的上缘, 这一行）。
    pub rows: Vec<(f32, Row)>,
    pub height: f32,
    /// 节头多高、卡格多大、格间距（物理像素）；卡流四周留一个间距（影子不被裁掉）。
    pub head: f32,
    pub cell: [f32; 2],
    pub gap: f32,
}

/// width：卡流宽；sections：每节（几张, 折起没有）。卡宽不小于托盘卡的宽，一排摆得下几张就几张、撑满。
pub fn flow(theme: &Theme, width: f32, d: f32, sections: impl IntoIterator<Item = (usize, bool)>) -> Flow {
    let (page, card) = (theme.ui_style("board_list", &[]), theme.ui_style("inbox_card_tray", &[]));
    let (gap, head) = (page.band * d, page.size[1] * d);
    let inner = (width - 2.0 * gap).max(1.0);
    let cols = (((inner + gap) / (card.size[0] * d + gap)).floor() as usize).max(1);
    let cell = [(inner - gap * (cols - 1) as f32) / cols as f32, card.size[1] * d];
    let mut rows = Vec::new();
    let mut y = 0.0;
    for (k, (n, folded)) in sections.into_iter().enumerate() {
        rows.push((y, Row::Head(k)));
        y += head + gap / 2.0;
        if folded {
            continue;
        }
        for a in (0..n).step_by(cols) {
            rows.push((y, Row::Cards(k, a..(a + cols).min(n))));
            y += cell[1] + gap;
        }
    }
    Flow { rows, height: y + gap, head, cell, gap }
}

impl Flow {
    /// 滚到 top、框高 view 时看得见的那几行（行按上缘从小到大，二分找头尾）。
    pub fn visible(&self, top: f32, view: f32) -> &[(f32, Row)] {
        let tall = self.head.max(self.cell[1]);
        let a = self.rows.partition_point(|(y, _)| y + tall < top);
        let b = self.rows.partition_point(|(y, _)| *y <= top + view);
        &self.rows[a..b.max(a)]
    }
}
