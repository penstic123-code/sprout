//! 闪卡页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题、文件夹个数，输出每一块的矩形（物理像素）。
//! 卡包里的网格可以滚：只给网格那块和一格多大，第 i 张卡在哪、屏上看得到哪几张按滚动量现算（同 list_page/place.rs），
//! 两千张的包每帧只摆、只画屏上那一屏。
//! 数全在主题 `[ui.recall*]`；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。

use std::ops::Range;

use kb_scene::draw::Rect;
use kb_theme::Theme;

pub struct Places {
    /// 顶上一整行（标题 / 返回 + 右侧操作钮都在这一行竖着居中）。
    pub head: Rect,
    pub title: Rect,
    pub plus: Rect,
    /// 首页：左栏文件夹滚动区、每个文件夹的位置、内容总高、右栏。
    pub folder_area: Rect,
    pub folder_content: f32,
    pub folders: Vec<Rect>,
    pub side: Rect,
    /// 顶层卡包里：子卡包那一排（含末尾的新建钮），放不下就换行；别处是空的。
    pub subs: Vec<Rect>,
    /// 卡包里：筛选片和排序那一行；网格滚动的那一块（筛选行以下到页底、左右到页边，卡的影子不被裁）、
    /// 第一格左上角、一行几张、一格宽高、格间距。
    pub filter: Rect,
    pub grid: Rect,
    first: [f32; 2],
    cols: usize,
    cell: [f32; 2],
    gap: f32,
}

/// area：白板露出来的那块；folders：首页要摆几个文件夹；subs：子卡包那一排每个钮的宽（物理像素，不要这一排就给空的）。
pub fn places(theme: &Theme, area: Rect, dpr: f32, folders: usize, subs: &[f32]) -> Places {
    let part = |p: &str| theme.ui_style(p, &[]);
    let (page, today, plus, folder, side) = (part("recall"), part("recall_today"), part("recall_plus"), part("recall_folder"), part("recall_side"));
    let d = dpr;
    let m = page.padding * d;
    let [x0, y0, x1, y1] = [area[0] + m, area[1] + m / 2.0, area[2] - m, area[3]];
    // 顶上一行：左标题，右边 ＋，都在这一行里竖着居中。
    let head_h = page.size[1] * d;
    let head = [x0, y0, x1, y0 + head_h];
    let mid = |h: f32, top: f32, row: f32| top + (row - h) / 2.0;
    let [pw, ph] = plus.size.map(|v| v * d);
    let plus_r = [x1 - pw, mid(ph, y0, head_h), x1, mid(ph, y0, head_h) + ph];
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
    // 首页两栏：顶栏下面直接是左栏文件夹和右栏预览（不再放无用的"今天 / 开始"大行）。
    let top = y0 + head_h + gap * 2.0;
    let w = x1 - x0;
    let side_w = (w * side.scale).max(side.size[0] * d).min(w);
    let side_r = [x1 - side_w, top, x1, y1];
    let [fw, fh] = folder.size.map(|v| v * d);
    let fg = folder.padding * d;
    // 左栏和右栏之间留一个文件夹间距。
    let cols = (((side_r[0] - x0) / (fw + fg)).floor() as usize).max(1);
    let folders: Vec<Rect> = (0..folders)
        .map(|i| {
            let (c, r) = ((i % cols) as f32, (i / cols) as f32);
            let (fx, fy) = (x0 + c * (fw + fg), top + r * (fh + fg));
            [fx, fy, fx + fw, fy + fh]
        })
        .collect();
    let folder_area = [area[0], top - fg / 2.0, side_r[0], y1];
    let folder_content = folders.last().map_or(0.0, |r| r[3] - folder_area[1] + fg);
    // 卡包里：顶上一行之下是筛选那一行，再下面网格：一行放得下几张最小宽的卡放几张，卡按 3:2 均分宽。
    let (card, filter) = (part("recall_card"), part("recall_filter"));
    let mut ty = y0 + head_h + gap;
    let sub_h = part("button").size[1] * d;
    let mut sx = x0;
    let sub_rects: Vec<Rect> = subs
        .iter()
        .map(|&sw| {
            if sx > x0 && sx + sw > x1 {
                (sx, ty) = (x0, ty + sub_h + gap);
            }
            let r = [sx, ty, sx + sw, ty + sub_h];
            sx += sw + gap;
            r
        })
        .collect();
    if let Some(last) = sub_rects.last() {
        ty = last[3] + gap * 2.0;
    }
    let filter_r = [x0, ty, x1, ty + filter.size[1] * d];
    let cg = card.band * d;
    let n = (((w + cg) / (card.size[0] * d + cg)).floor() as usize).max(1);
    let cw = (w - cg * (n - 1) as f32) / n as f32;
    let ch = cw * card.size[1] / card.size[0];
    let grid = [area[0], filter_r[3], area[2], y1];
    let col = today.padding * d;
    let first = [x0, filter_r[3] + col / 2.0];
    Places { head, title: [x0, y0, plus_r[0] - gap, y0 + head_h], plus: plus_r, folder_area, folder_content, folders, side: side_r, subs: sub_rects, filter: filter_r, grid, first, cols: n, cell: [cw, ch], gap: cg }
}

impl Places {
    /// 网格第 i 张卡（top = 网格往上滚了多少）。
    pub fn card(&self, i: usize, top: f32) -> Rect {
        let (c, r) = ((i % self.cols) as f32, (i / self.cols) as f32);
        let (x, y) = (self.first[0] + c * (self.cell[0] + self.gap), self.first[1] + r * (self.cell[1] + self.gap) - top);
        [x, y, x + self.cell[0], y + self.cell[1]]
    }

    /// 网格内容多高（cards 张）。
    pub fn grid_content(&self, cards: usize) -> f32 {
        let rows = cards.div_ceil(self.cols) as f32;
        let lead = self.first[1] - self.grid[1];
        2.0 * lead + (rows * (self.cell[1] + self.gap) - self.gap).max(0.0)
    }

    /// 屏上看得到的卡（下标范围，按整行）。
    pub fn cards_in(&self, top: f32, cards: usize) -> Range<usize> {
        let (step, h, lead) = (self.cell[1] + self.gap, self.grid[3] - self.grid[1], self.first[1] - self.grid[1]);
        let rows = ((top - lead) / step).max(0.0) as usize..((top + h - lead) / step).ceil().max(0.0) as usize;
        (rows.start * self.cols).min(cards)..(rows.end * self.cols).min(cards)
    }
}
