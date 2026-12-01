//! 目录视图的摆放（只算矩形，不画）：右上"白板 | 目录"（和白板档同一个位置）、它左边放批量操作的那一行、
//! 左边的白板树、右边分节的卡流。卡流是瀑布流：各列同宽、每张卡保持它在白板上的高宽比，高度由数据就知道、不用量字，几千张也只画看得见的。数全在主题 `[ui.board_list*]`。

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

/// 一张摆好的卡：第几节的第几张，和它在内容坐标里的左上角、高（宽是各列同一个 `Flow::col`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub section: usize,
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

pub struct Flow {
    /// （内容坐标里的上缘, 第几节）：节头横跨整宽。
    pub heads: Vec<(f32, usize)>,
    /// 全部卡，按上缘从小到大（瀑布流每次放进最矮的一列，上缘天然不降）。
    pub slots: Vec<Slot>,
    pub height: f32,
    /// 节头多高、列宽、格间距（物理像素）；卡流四周留一个间距（影子不被裁掉）。
    pub head: f32,
    pub col: f32,
    pub gap: f32,
    /// 最高那张卡的高：找看得见的卡时往上多看这么多。
    tall: f32,
}

/// width：卡流宽；sections：每节（几张, 折起没有）；card_h：（第几节, 第几张, 列宽）→ 卡高。列宽不小于托盘卡的宽，一排摆得下几列就几列、撑满；
/// 各列同宽，卡高由调用方按列宽给（view.rs：不超过白板上那个形、也不超过内容要的），每张放进此刻最矮的那一列；节头横跨整宽、节与节不混。
pub fn flow(theme: &Theme, width: f32, d: f32, sections: impl IntoIterator<Item = (usize, bool)>, mut card_h: impl FnMut(usize, usize, f32) -> f32) -> Flow {
    let (page, card) = (theme.ui_style("board_list", &[]), theme.ui_style("inbox_card_tray", &[]));
    let (gap, head) = (page.band * d, page.size[1] * d);
    let inner = (width - 2.0 * gap).max(1.0);
    let cols = (((inner + gap) / (card.size[0] * d + gap)).floor() as usize).max(1);
    let col = (inner - gap * (cols - 1) as f32) / cols as f32;
    let (mut heads, mut slots, mut tall) = (Vec::new(), Vec::new(), 0.0f32);
    let mut y = 0.0;
    for (k, (n, folded)) in sections.into_iter().enumerate() {
        heads.push((y, k));
        y += head + gap / 2.0;
        if folded {
            continue;
        }
        let mut ends = vec![y; cols];
        for index in 0..n {
            let c = (0..cols).min_by(|&a, &b| ends[a].total_cmp(&ends[b])).expect("至少一列");
            let h = card_h(k, index, col);
            slots.push(Slot { section: k, index, x: c as f32 * (col + gap), y: ends[c], h });
            ends[c] += h + gap;
            tall = tall.max(h);
        }
        y = ends.into_iter().fold(y, f32::max);
    }
    Flow { heads, slots, height: y + gap, head, col, gap, tall }
}

impl Flow {
    /// 滚到 top、框高 view 时看得见的卡（上缘不降，二分找头尾）。
    pub fn visible_slots(&self, top: f32, view: f32) -> &[Slot] {
        let a = self.slots.partition_point(|s| s.y + self.tall < top);
        let b = self.slots.partition_point(|s| s.y <= top + view);
        &self.slots[a..b.max(a)]
    }

    /// 看得见的节头。
    pub fn visible_heads(&self, top: f32, view: f32) -> &[(f32, usize)] {
        let a = self.heads.partition_point(|(y, _)| y + self.head < top);
        let b = self.heads.partition_point(|(y, _)| *y <= top + view);
        &self.heads[a..b.max(a)]
    }
}
