//! 闪卡页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题、文件夹个数，输出每一块的矩形（物理像素）。
//! 数全在主题 `[ui.recall*]`；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。

use kb_scene::draw::Rect;
use kb_theme::Theme;

pub struct Places {
    /// 整页（铺桌面色，挡住下面的白板）。
    pub page: Rect,
    pub title: Rect,
    pub search: Rect,
    pub plus: Rect,
    /// 卡包页顶行右边：开始钮（复习这一包），＋ 在它右边（同首页的 plus 位）。
    pub deck_start: Rect,
    /// 今天这一行：大数字、分段条（图例在它下面 band 处）、开始钮。
    pub num: Rect,
    pub bar: Rect,
    pub start: Rect,
    /// 首页：左栏的文件夹（按页面顺序）、右栏。卡包里：网格的那一块（筛选那一行在它顶上）。
    pub folders: Vec<Rect>,
    pub side: Rect,
    /// 卡包里：筛选片和排序那一行、网格里的卡（按页面顺序）。
    pub filter: Rect,
    pub cards: Vec<Rect>,
}

/// area：白板露出来的那块；folders：首页要摆几个文件夹；cards：卡包里网格要摆几张卡。
pub fn places(theme: &Theme, area: Rect, dpr: f32, folders: usize, cards: usize) -> Places {
    let part = |p: &str| theme.ui_style(p, &[]);
    let (page, today, bar, start, search, plus, folder, side) =
        (part("recall"), part("recall_today"), part("recall_bar"), part("recall_start"), part("recall_search"), part("recall_plus"), part("recall_folder"), part("recall_side"));
    let d = dpr;
    let m = page.padding * d;
    let [x0, y0, x1, y1] = [area[0] + m, area[1] + m / 2.0, area[2] - m, area[3]];
    // 顶上一行：左标题，右边 ＋ 和它左边的搜索框，都在这一行里竖着居中。
    let head = page.size[1] * d;
    let mid = |h: f32, top: f32, row: f32| top + (row - h) / 2.0;
    let [pw, ph] = plus.size.map(|v| v * d);
    let plus_r = [x1 - pw, mid(ph, y0, head), x1, mid(ph, y0, head) + ph];
    let [sw, sh] = search.size.map(|v| v * d);
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
    let [dsw, dsh] = start.size.map(|v| v * d);
    let deck_start = [plus_r[0] - gap - dsw, mid(dsh, y0, head), plus_r[0] - gap, mid(dsh, y0, head) + dsh];
    let search_r = [plus_r[0] - gap - sw, mid(sh, y0, head), plus_r[0] - gap, mid(sh, y0, head) + sh];
    // 今天：大数字一栏、分段条、开始钮从左往右，栏间距 today.padding。
    let ty = y0 + head;
    let row = today.size[1] * d;
    let col = today.padding * d;
    let num = [x0, ty, x0 + today.size[0] * d, ty + row];
    let [bw, bh] = bar.size.map(|v| v * d);
    let bar_r = [num[2] + col, mid(bh, ty, row) - bar.band * d / 2.0, num[2] + col + bw, mid(bh, ty, row) - bar.band * d / 2.0 + bh];
    // 下面两栏：右栏占页宽 scale（至少 size[0]），左栏摆文件夹，一行放得下几个放几个。
    let top = ty + row;
    let w = x1 - x0;
    let side_w = (w * side.scale).max(side.size[0] * d).min(w);
    let side_r = [x1 - side_w, top, x1, y1];
    // 开始钮和右栏左边对齐：图例比条长（按卡包数变），放在条后面会压住图例。
    let [stw, sth] = start.size.map(|v| v * d);
    let sx = side_r[0].max(bar_r[2] + col);
    let start_r = [sx, mid(sth, ty, row), sx + stw, mid(sth, ty, row) + sth];
    let [fw, fh] = folder.size.map(|v| v * d);
    let fg = folder.padding * d;
    // 左栏和右栏之间留一个文件夹间距。
    let cols = (((side_r[0] - x0) / (fw + fg)).floor() as usize).max(1);
    let folders = (0..folders).map(|i| {
        let (c, r) = ((i % cols) as f32, (i / cols) as f32);
        let (fx, fy) = (x0 + c * (fw + fg), top + r * (fh + fg));
        [fx, fy, fx + fw, fy + fh]
    });
    // 卡包里：顶上一行之下是筛选那一行，再下面网格：一行放得下几张最小宽的卡放几张，卡按 3:2 均分宽。
    let (card, filter) = (part("recall_card"), part("recall_filter"));
    let filter_r = [x0, ty, x1, ty + filter.size[1] * d];
    let cg = card.band * d;
    let n = (((w + cg) / (card.size[0] * d + cg)).floor() as usize).max(1);
    let cw = (w - cg * (n - 1) as f32) / n as f32;
    let ch = cw * card.size[1] / card.size[0];
    let gy = filter_r[3] + col / 2.0;
    let cards = (0..cards).map(|i| {
        let (c, r) = ((i % n) as f32, (i / n) as f32);
        let (cx, cy) = (x0 + c * (cw + cg), gy + r * (ch + cg));
        [cx, cy, cx + cw, cy + ch]
    });
    Places { page: area, title: [x0, y0, search_r[0], y0 + head], search: search_r, plus: plus_r, deck_start, num, bar: bar_r, start: start_r, folders: folders.collect(), side: side_r, filter: filter_r, cards: cards.collect() }
}
