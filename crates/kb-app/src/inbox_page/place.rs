//! 收集盒页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题和要摆几样东西，输出每一块的矩形（物理像素，没滚动时的位置）。
//! 从上往下：顶行（名字、张数、时间 / 主题切换）→ 昨晚整理一行（展开时下面逐张一行）→ 柜子（浅槽）。柜子里：主题视图是
//! 一排排抽屉面、细线、拉开那格的头一行和卡列；时间视图是一条竖时间线（左边留一栏），节点分年和月（月缩进在年下面，圆点都在线上）；月节点从上往下是节点名一行、
//! 一排小格（放不下换排）、开着那格的卡列（周格按天分，每天一个小标题）。数全在主题 `[ui.inbox*]`；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。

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
    /// 柜身；主题视图的抽屉面（按抽屉顺序）、面下面那道细线的 y 和拉开那格的头一行（时间视图都是空的 / 零）。
    pub cab: Rect,
    pub faces: Vec<Rect>,
    pub sep: f32,
    pub head: Rect,
    /// 时间线（一根竖线的两头；主题视图没有，零矩形）。
    pub line: Rect,
    /// 时间视图一个节点一项；主题视图只有拉开那格一项。
    pub nodes: Vec<NodePlace>,
}

#[derive(Clone, Default)]
pub struct NodePlace {
    /// 是第几组。
    pub drawer: usize,
    /// 节点名那一行和线上的圆点（主题视图是零矩形）。
    pub title: Rect,
    pub dot: Rect,
    /// "都照建议放好"（没有就是零矩形）：时间视图在节点名那行右端，主题视图在头一行右端。
    pub all: Rect,
    /// 节点名下面露出来的那块（折起 / 展开时缩高，里面的东西按它裁）。
    pub body: Rect,
    /// 小格；节点折到底是空的。
    pub boxes: Vec<Rect>,
    /// 开着那格的卡，按天分；折着是空的。
    pub days: Vec<DayPlace>,
    /// 停稳了（节点和卡区都全开）：卡才有点按块。
    pub settled: bool,
}

#[derive(Clone, Default)]
pub struct DayPlace {
    /// 日期小标题（没有小标题是零矩形）。
    pub head: Rect,
    pub cards: Vec<Rect>,
}

/// 要摆的一组。
pub struct NodeIn {
    pub drawer: usize,
    pub titled: bool,
    /// 年下面的月：名字、小格和卡再往里缩一档。
    pub nested: bool,
    pub all: bool,
    /// 节点展开了几成（1 全开，0 折起）。
    pub reveal: f32,
    pub boxes: usize,
    pub cards: Option<CardsIn>,
}

/// 开着那格的卡：按天分的几截（有没有小标题、是组里第几到第几样）、卡区展开了几成。
pub struct CardsIn {
    pub days: Vec<(bool, Range<usize>)>,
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
        for r in [&mut self.back, &mut self.name, &mut self.count, &mut self.switch, &mut self.import, &mut self.progress, &mut self.last, &mut self.last_block, &mut self.cab, &mut self.head, &mut self.line] {
            mv(r);
        }
        let nodes = self.nodes.iter_mut().flat_map(|n| {
            let days = n.days.iter_mut().flat_map(|s| std::iter::once(&mut s.head).chain(s.cards.iter_mut()));
            [&mut n.title, &mut n.dot, &mut n.all, &mut n.body].into_iter().chain(n.boxes.iter_mut()).chain(days)
        });
        for r in self.last_rows.iter_mut().chain(self.faces.iter_mut()).chain(nodes) {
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
    /// 主题视图几格抽屉面；时间视图是 0。
    pub faces: usize,
    /// 导入正在跑（或刚出错）：顶行下面留一行放进度。
    pub progress: bool,
    pub nodes: Vec<NodeIn>,
}

/// area：白板露出来的那块。heights：第几组里这几张卡在给定列宽下各多高（卡高按列宽断行，所以列宽由这里定好再问）；
/// 只问露着的卡。
pub fn places(theme: &Theme, area: Rect, d: f32, n: &Counts, mut heights: impl FnMut(usize, Range<usize>, f32) -> Vec<f32>) -> Places {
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
    // 柜子：浅槽。主题视图里一排排抽屉面，一排最多放几格放几格，排数定了以后每排一样多（5 格排 3 + 2）。
    let pad = cab.padding * d;
    p.cab = [x0, y, x1, y];
    let (ix0, ix1) = (x0 + pad, x1 - pad);
    let iw = ix1 - ix0;
    let mut y = y + pad;
    let [aw, ah] = all.size.map(|v| v * d);
    let right = |y: f32, h: f32| [ix1 - aw, y + (h - ah) / 2.0, ix1, y + (h + ah) / 2.0];
    // 主题视图的"都照建议放好"在头一行右端。
    let mut head_all = [0.0; 4];
    if n.faces > 0 {
        let fg = face.padding * d;
        let [fw, fh] = face.size.map(|v| v * d);
        let most = (((iw + fg) / (fw + fg)).floor() as usize).clamp(1, n.faces);
        let rows = n.faces.div_ceil(most);
        let per = n.faces.div_ceil(rows);
        let cw = (iw - fg * (per - 1) as f32) / per as f32;
        p.faces = (0..n.faces)
            .map(|i| {
                let (c, r) = ((i % per) as f32, (i / per) as f32);
                let (fx, fy) = (ix0 + c * (cw + fg), y + r * (fh + fg));
                [fx, fy, fx + cw, fy + fh]
            })
            .collect();
        y += rows as f32 * fh + (rows - 1) as f32 * fg + pad;
        p.sep = y;
        // 拉开那格的头一行，下面卡列。
        let hh = drawer.size[1] * d;
        p.head = [ix0, y, ix1, y + hh];
        head_all = right(y, hh);
        y += hh;
    }
    // 时间线占左边一栏，节点名、小格和卡往右让开；节点从上往下接着排。
    let (line, dot, boxed, day) = (part("inbox_line"), part("inbox_node"), part("inbox_box"), part("inbox_day"));
    let titled = n.nodes.iter().any(|s| s.titled);
    let [gutter, th] = if titled { line.size.map(|v| v * d) } else { [0.0; 2] };
    let (lx, cx) = (ix0 + gutter / 2.0, ix0 + gutter);
    let spec = Spec { col: cols.size[0] * d, gap: cols.padding * d, row_gap: cols.band * d, max: cols.lift.max(1.0) as usize };
    // 卡只在月节点（时间线）或主题格里出现，列宽按它们的左边算。
    let indent = part("inbox_indent").size[0] * d;
    let (_, cw) = card_columns::fit(ix1 - cx - if titled { indent } else { 0.0 }, spec);
    for node in &n.nodes {
        let cx = if node.nested { cx + indent } else { cx };
        let mut np = NodePlace { drawer: node.drawer, settled: node.reveal >= 1.0, ..NodePlace::default() };
        if node.titled {
            np.title = [cx, y, ix1, y + th];
            // 圆点跟着节点名缩进：在节点名左边让出的那一栏正中。
            let (dx, [rx, ry]) = (cx - gutter / 2.0, dot.size.map(|v| v * d / 2.0));
            np.dot = [dx - rx, y + th / 2.0 - ry, dx + rx, y + th / 2.0 + ry];
        }
        if node.all {
            np.all = if node.titled { right(y, th) } else { head_all };
        }
        if node.titled {
            y += th;
        }
        np.body = [cx, y, ix1, y];
        if node.reveal > 0.0 {
            // 节点名下面、下一个节点名上面留一点空，跟着一起收放。
            let (above, below) = if node.titled { (line.padding * d, line.band * d) } else { (0.0, 0.0) };
            let mut at = y + above;
            if node.boxes > 0 {
                // 小格一样大，从左往右排，放不下换排。
                let [bw, bh] = boxed.size.map(|v| v * d);
                let gap = boxed.padding * d;
                let per = (((ix1 - cx + gap) / (bw + gap)).floor() as usize).max(1);
                np.boxes = (0..node.boxes)
                    .map(|i| {
                        let (fx, fy) = (cx + (i % per) as f32 * (bw + gap), at + (i / per) as f32 * (bh + gap));
                        [fx, fy, fx + bw, fy + bh]
                    })
                    .collect();
                at = np.boxes.last().map_or(at, |r| r[3]);
            }
            if let Some(cards) = &node.cards {
                np.settled &= cards.reveal >= 1.0;
                let top = at;
                if node.boxes > 0 {
                    at += boxed.band * d;
                }
                for (k, (headed, range)) in cards.days.iter().enumerate() {
                    if k > 0 {
                        at += day.padding * d;
                    }
                    let mut dp = DayPlace::default();
                    if *headed {
                        dp.head = [cx, at, ix1, at + day.size[1] * d];
                        at = dp.head[3];
                    }
                    let laid = card_columns::columns(cx, at, ix1 - cx, spec, &heights(node.drawer, range.clone(), cw));
                    at += laid.height;
                    dp.cards = laid.rects;
                    np.days.push(dp);
                }
                at = top + (at - top) * cards.reveal;
            }
            let h = (at - y + below) * node.reveal;
            np.body[3] = y + h;
            y += h;
        }
        p.nodes.push(np);
    }
    if let (true, Some(first), Some(last)) = (titled, p.nodes.first(), p.nodes.last()) {
        let mid = |r: Rect| (r[1] + r[3]) / 2.0;
        // 最后一个节点开着：线陪到它的内容底下；折着：停在它的圆点上。
        let end = if last.body[3] > last.body[1] { last.body[3] } else { mid(last.dot) };
        p.line = [lx, mid(first.dot), lx, end];
    }
    p.cab[3] = y + pad;
    p.content = p.cab[3] + m - area[1];
    p
}
