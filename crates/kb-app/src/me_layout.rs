//! 个人页的摆放（design/ui-redesign.md「个人页规矩」）：唯一的摆放函数 `place`，输入窗口里能用的那块、主题、区域数，输出各块的矩形。
//! 版面宽 = 两列 + 中间的缝（[ui.me] col、gap），在那块里居中、不随窗口变宽；窗口窄了就收窄。上面一张记录卡占满，下面两张半宽卡等高。
//! 高度由内容定（字的行高取各自部件的字号 × 行高，格子按列宽平分成正方）；内容比窗口高时由页面整体滚动（me_page.rs）。
//! 全部是物理像素；area 的顶就是内容的顶（滚动时调用方把它往上挪）。

use kb_scene::draw::Rect;
use kb_theme::Theme;

pub struct Geo {
    /// 顶行：名字、右边"设置"钮。
    pub name: Rect,
    pub settings: Rect,
    pub rec: Card,
    pub ai: Card,
    pub sync: Card,
    /// 内容总高（含上下留白）。
    pub height: f32,
}

/// 一张卡：外框、内容框（去掉内边距），和卡里按顺序排下来的各行。
pub struct Card {
    pub frame: Rect,
    pub rows: Vec<Rect>,
}

/// 记录卡里各行的下标（`Card::rows`）。
pub mod rec {
    pub const NUMS: usize = 0;
    pub const MONTHS: usize = 1;
    pub const GRID: usize = 2;
    /// 有区域时才有：分段条、图例。
    pub const SPLIT: usize = 3;
    pub const LEGEND: usize = 4;
}

/// AI 卡、备份卡里各行的下标：标题、大数字（AI）、柱（AI）、两行合计（AI）。
pub mod side {
    pub const HEAD: usize = 0;
    pub const NUM: usize = 1;
    pub const BARS: usize = 2;
    pub const ROWS: usize = 3;
}

/// 一个部件的字占多高（物理像素）。
pub fn line(theme: &Theme, part: &str, d: f32) -> f32 {
    let t = theme.ui_style(part, &[]).title;
    t.size * t.line_height * d
}

/// area：页面能用的那块（导航条下面整宽）；regions：记录卡里要列几个区域（0 就不画分段条和图例）。
pub fn place(theme: &Theme, area: Rect, regions: usize, d: f32) -> Geo {
    let m = &theme.ui.me;
    let px = |v: f32| v * d;
    let width = (px(2.0 * m.col + m.gap)).min(area[2] - area[0] - 2.0 * px(m.gap));
    let x0 = (area[0] + area[2] - width) / 2.0;
    let x1 = x0 + width;
    let mut y = area[1] + px(m.top);
    let button = theme.ui_style("button", &[]).size.map(px);
    let name = [x0, y, x1 - button[0], y + px(m.head)];
    let settings = [x1 - button[0], y + (px(m.head) - button[1]) / 2.0, x1, y + (px(m.head) + button[1]) / 2.0];
    y += px(m.head + m.head_gap);

    // 记录卡：数（大数字 + 下面的名字）、月份、格子、分段条、图例。
    let (pad, inner) = (px(m.pad), width - 2.0 * px(m.pad));
    let meta = line(theme, "me_meta", d);
    let nums = line(theme, "me_big", d) + px(m.label_gap) + meta;
    let cell = (inner - (m.weeks - 1.0) * px(m.cell_gap)) / m.weeks;
    let grid = 7.0 * cell + 6.0 * px(m.cell_gap);
    let legend_rows = regions.div_ceil(m.legend_cols.max(1.0) as usize);
    let mut heights = vec![(nums, 0.0), (meta, px(m.rec_gap)), (grid, px(m.month_gap))];
    if regions > 0 {
        heights.push((px(m.split_h), px(m.rec_gap)));
        heights.push((legend_rows as f32 * px(m.legend_row), px(m.rec_gap) / 2.0));
    }
    let rec = stack([x0, y, x1], pad, &heights);
    y = rec.frame[3] + px(m.gap);

    // 下面两张半宽卡等高：AI 卡按柱最矮时的高，备份卡跟它一样高（只有标题）。
    let half = (width - px(m.gap)) / 2.0;
    let head = line(theme, "me_head", d);
    let num = line(theme, "me_num", d) + px(m.label_gap) + meta;
    let gap = px(m.card_gap);
    let ai = stack([x0, y, x0 + half], pad, &[(head, 0.0), (num, gap), (px(m.bar_min), gap), (2.0 * px(m.row) + px(m.row_gap), gap)]);
    let sync = Card { frame: [x1 - half, y, x1, ai.frame[3]], rows: vec![[x1 - half + pad, y + pad, x1 - pad, y + pad + head]] };
    let height = ai.frame[3] + px(m.bottom) - area[1];
    Geo { name, settings, rec, ai, sync, height }
}

/// 一张卡：从顶往下排各行（高, 和上一行的距离），四周留 pad。x：[左, 顶, 右]。
fn stack([left, top, right]: [f32; 3], pad: f32, rows: &[(f32, f32)]) -> Card {
    let mut y = top + pad;
    let rows: Vec<Rect> = rows
        .iter()
        .map(|&(h, before)| {
            y += before;
            let r = [left + pad, y, right - pad, y + h];
            y += h;
            r
        })
        .collect();
    Card { frame: [left, top, right, y + pad], rows }
}
