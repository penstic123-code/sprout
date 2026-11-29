//! 收集盒页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题和要摆几样东西，输出每一块的矩形（物理像素，没滚动时的位置）。
//! 从上往下：顶行（名字、张数、时间 / 主题切换）→ 昨晚整理一行（展开时下面逐张一行）→ 柜子（浅槽：一排排抽屉面、细线、
//! 拉开那格的头一行、一段段的段名和卡列；时间视图左边留一栏放时间线）。数全在主题 `[ui.inbox*]`；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。

use std::ops::Range;

use kb_scene::{
    card_columns::{self, Spec},
    draw::Rect,
};
use kb_theme::Theme;

#[derive(Clone, Default)]
pub struct Places {
    /// 整页（铺桌面色，挡住下面的白板）和内容总高（滚动用）。
    pub page: Rect,
    pub content: f32,
    /// 顶行：返回白板、名字、张数、切换。
    pub back: Rect,
    pub name: Rect,
    pub count: Rect,
    pub switch: Rect,
    /// 顶行右端的"导入"钮；顶行下面导入进度那一行（没在导入是零矩形）。
    pub import: Rect,
    pub progress: Rect,
    /// 昨晚整理：那一行、展开后整块（铺浅底）、清单的每一行。没有就是零矩形。
    pub last: Rect,
    pub last_block: Rect,
    pub last_rows: Vec<Rect>,
    /// 柜身、抽屉面（按抽屉顺序）、面下面那道细线的 y。
    pub cab: Rect,
    pub faces: Vec<Rect>,
    pub sep: f32,
    /// 拉开那格：头一行、右边"都照建议放好"、时间线（一根竖线的两头；主题格没有，零矩形）、各段。
    pub head: Rect,
    pub all: Rect,
    pub line: Rect,
    pub sections: Vec<SectionPlace>,
}

/// 拉开那格里的一段。
#[derive(Clone, Default)]
pub struct SectionPlace {
    /// 段名那一行和线上的节点（没有段名的段是零矩形）。
    pub title: Rect,
    pub node: Rect,
    /// 卡区露出来的那块（折起 / 展开时按 reveal 缩高，卡按它裁）。
    pub body: Rect,
    /// 这一段的卡（按抽屉里的顺序）；折到底是空的。
    pub cards: Vec<Rect>,
    pub reveal: f32,
}

/// 要摆的一段：有没有段名、是抽屉里第几到第几样、卡区展开了几成（1 全开，0 折起）。
pub struct SectionIn {
    pub titled: bool,
    pub range: Range<usize>,
    pub reveal: f32,
}

impl Places {
    /// 整页内容往上挪 dy（滚动）：除了整页本身，每一块都挪。
    pub fn shift(&mut self, dy: f32) {
        let mv = |r: &mut Rect| {
            if *r != [0.0; 4] {
                r[1] -= dy;
                r[3] -= dy;
            }
        };
        for r in [&mut self.back, &mut self.name, &mut self.count, &mut self.switch, &mut self.import, &mut self.progress, &mut self.last, &mut self.last_block, &mut self.cab, &mut self.head, &mut self.all, &mut self.line] {
            mv(r);
        }
        let sections = self.sections.iter_mut().flat_map(|s| [&mut s.title, &mut s.node, &mut s.body].into_iter().chain(s.cards.iter_mut()));
        for r in self.last_rows.iter_mut().chain(self.faces.iter_mut()).chain(sections) {
            mv(r);
        }
        self.sep -= dy;
    }
}

/// 要摆的东西有多少。
pub struct Counts {
    /// 名字、张数这两段字的宽（物理像素，调用方量好）。
    pub name_w: f32,
    pub count_w: f32,
    /// 有没有昨晚整理那一行；展开时清单几行（收起是 0）。
    pub last: bool,
    pub last_rows: usize,
    pub drawers: usize,
    /// 导入正在跑（或刚出错）：顶行下面留一行放进度。
    pub progress: bool,
    /// 拉开那格的各段。
    pub sections: Vec<SectionIn>,
}

/// area：白板露出来的那块。heights：拉开那格里这几张卡在给定列宽下各多高（卡高按列宽断行，所以列宽由这里定好再问）；
/// 只问露着的段。
pub fn places(theme: &Theme, area: Rect, d: f32, n: &Counts, mut heights: impl FnMut(Range<usize>, f32) -> Vec<f32>) -> Places {
    let part = |p: &str| theme.ui_style(p, &[]);
    let (page, switch, last, row, cab, face, drawer, all, cols) =
        (part("inbox"), part("inbox_switch"), part("inbox_last"), part("inbox_last_row"), part("inbox_cab"), part("inbox_face"), part("inbox_drawer"), part("inbox_all"), part("inbox_cols"));
    let m = page.padding * d;
    let band = page.band * d;
    // 内容一栏：最宽 size[0]，在露出来的那块里居中。
    let w = (area[2] - area[0] - 2.0 * m).min(page.size[0] * d).max(0.0);
    let x0 = (area[0] + area[2] - w) / 2.0;
    let x1 = x0 + w;
    let mut y = area[1] + m / 2.0;
    let mut p = Places { page: area, ..Places::default() };
    // 顶行：返回、名字、张数、切换从左往右，都在这一行里竖着居中（字的高由画的人按这一格居中）。
    let head = page.size[1] * d;
    let [bw, bh] = part("icon_button").size.map(|v| v * d);
    p.back = [x0, y + (head - bh) / 2.0, x0 + bw, y + (head + bh) / 2.0];
    let gap = switch.padding * d / 2.0;
    let nx = p.back[2] + gap;
    p.name = [nx, y, nx + n.name_w, y + head];
    p.count = [p.name[2] + gap, y, p.name[2] + gap + n.count_w, y + head];
    let [sw, sh] = switch.size.map(|v| v * d);
    let sx = p.count[2] + switch.padding * d;
    p.switch = [sx, y + (head - sh) / 2.0, sx + sw, y + (head + sh) / 2.0];
    let [iw, ih] = part("button").size.map(|v| v * d);
    p.import = [x1 - iw, y + (head - ih) / 2.0, x1, y + (head + ih) / 2.0];
    y += head;
    if n.progress {
        let rh = part("import_row").size[1] * d;
        p.progress = [x0, y, x1, y + rh];
        y += rh;
    }
    y += band;
    // 昨晚整理：一行，展开时下面逐张一行，整块铺浅底。
    if n.last {
        let lh = last.size[1] * d;
        p.last = [x0, y, x1, y + lh];
        let rh = row.size[1] * d;
        p.last_rows = (0..n.last_rows).map(|i| [x0 + last.padding * d, y + lh + i as f32 * rh, x1 - last.padding * d, y + lh + (i + 1) as f32 * rh]).collect();
        let bottom = y + lh + n.last_rows as f32 * rh + if n.last_rows > 0 { last.padding * d / 2.0 } else { 0.0 };
        p.last_block = [x0, y, x1, bottom];
        y = bottom + band;
    }
    // 柜子：浅槽里一排排抽屉面。一排最多放几格放几格，排数定了以后每排一样多（5 格排 3 + 2）。
    let pad = cab.padding * d;
    p.cab = [x0, y, x1, y];
    let (ix0, ix1) = (x0 + pad, x1 - pad);
    let iw = ix1 - ix0;
    let mut y = y + pad;
    if n.drawers > 0 {
        let fg = face.padding * d;
        let [fw, fh] = face.size.map(|v| v * d);
        let most = (((iw + fg) / (fw + fg)).floor() as usize).clamp(1, n.drawers);
        let rows = n.drawers.div_ceil(most);
        let per = n.drawers.div_ceil(rows);
        let cw = (iw - fg * (per - 1) as f32) / per as f32;
        p.faces = (0..n.drawers)
            .map(|i| {
                let (c, r) = ((i % per) as f32, (i / per) as f32);
                let (fx, fy) = (ix0 + c * (cw + fg), y + r * (fh + fg));
                [fx, fy, fx + cw, fy + fh]
            })
            .collect();
        y += rows as f32 * fh + (rows - 1) as f32 * fg + pad;
        p.sep = y;
        // 拉开那格：头一行（右边"都照建议放好"），下面卡列。
        let hh = drawer.size[1] * d;
        p.head = [ix0, y, ix1, y + hh];
        let [aw, ah] = all.size.map(|v| v * d);
        p.all = [ix1 - aw, y + (hh - ah) / 2.0, ix1, y + (hh + ah) / 2.0];
        y += hh;
        // 时间线占左边一栏，段名和卡往右让开；各段从上往下接着排，每段自成一块卡列。
        let (line, node) = (part("inbox_line"), part("inbox_node"));
        let titled = n.sections.iter().any(|s| s.titled);
        let [gutter, th] = if titled { line.size.map(|v| v * d) } else { [0.0; 2] };
        let (lx, cx) = (ix0 + gutter / 2.0, ix0 + gutter);
        let spec = Spec { col: cols.size[0] * d, gap: cols.padding * d, row_gap: cols.band * d, max: cols.lift.max(1.0) as usize };
        let (_, cw) = card_columns::fit(ix1 - cx, spec);
        for sec in &n.sections {
            let mut sp = SectionPlace { reveal: sec.reveal, ..SectionPlace::default() };
            if sec.titled {
                sp.title = [cx, y, ix1, y + th];
                let [rx, ry] = node.size.map(|v| v * d / 2.0);
                sp.node = [lx - rx, y + th / 2.0 - ry, lx + rx, y + th / 2.0 + ry];
                y += th;
            }
            sp.body = [cx, y, ix1, y];
            if sec.reveal > 0.0 {
                // 段名下面、下一段段名上面留一点空，跟着卡区一起收放。
                let (above, below) = if sec.titled { (line.padding * d, line.band * d) } else { (0.0, 0.0) };
                let laid = card_columns::columns(cx, y + above, ix1 - cx, spec, &heights(sec.range.clone(), cw));
                let h = (above + laid.height + below) * sec.reveal;
                sp.cards = laid.rects;
                sp.body[3] = y + h;
                y += h;
            }
            p.sections.push(sp);
        }
        if let (true, Some(first), Some(last)) = (titled, p.sections.first(), p.sections.last()) {
            let mid = |r: Rect| (r[1] + r[3]) / 2.0;
            // 最后一段开着：线陪到它的卡底下；折着：停在它的节点上。
            let end = if last.body[3] > last.body[1] { last.body[3] } else { mid(last.node) };
            p.line = [lx, mid(first.node), lx, end];
        }
    }
    p.cab[3] = y + pad;
    p.content = p.cab[3] + m - area[1];
    p
}
