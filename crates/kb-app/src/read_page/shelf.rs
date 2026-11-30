//! 书架（ui-redesign.md「阅读规矩」书架、书脊、转身、打开的那本）：书脊立成一排站在一道软影上，最近读的在最左、默认封面朝前；
//! 书名竖排（作者、封面纹理没画：书卡上还没有作者，导入只有文件名）；
//! 悬停往上抽出，点一本绕书脊转成封面朝前、别的书让位。vello 是二维的：转身 = 宽从书脊走到封面（kb-motion），
//! 途中整本书按转到哪儿错切一点（`Prim::Layer` 的仿射）近似透视，不上三维。
//! 摆放只有 `layout` 一处（纯函数，输入每本此刻的宽高），画法在 `paint`；数全在主题 [ui.read]。

use std::path::PathBuf;

use kb_scene::pencil::Pen;
use kb_ui::{Cursor, Icon, geom::contains};
use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Paint, Prim, Rect};
use kb_theme::{ReadRule, Rgba, Theme};
use kb_ui::{Event, Flags, Ui, id::Id as UiId};

use super::Book;
use crate::{image_pick::Pick, interact::DOUBLE_CLICK, ops::Request, overlays::PageIn, progress_row, transfer::{Kind, Phase}};

fn id(part: &str) -> UiId {
    UiId::new("read_shelf").part(part)
}

#[derive(Default)]
pub struct Shelf {
    /// 最近打开过的书（供外部回书架时记住）。
    pub front: Option<Id>,
    /// 当前悬停翻开封面的那本（默认 None = 全部书脊朝前）。
    hovered: Option<Id>,
    /// 上一次点击（书 id、时刻），用于识别双击打开。
    last_click: Option<(Id, f64)>,
    /// 这一帧双击触发要打开的书。
    opened: Option<Id>,
    /// 每本书此刻的 [宽, 抽出, 0, 0]（逻辑像素）：转身和悬停只在这里过渡。
    motion: Motion<[f32; 4]>,
    /// 上一帧每本书的矩形（点哪本、悬停哪本按它认）。
    rects: Vec<(Id, Rect)>,
    /// 加书的选文件框（选完由 `take` 交出文件，ReadPage 发导入）。
    pick: Pick<Vec<PathBuf>>,
    /// 这一帧要发的命令（× 停掉导入）。
    pub asks: Vec<Request>,
    /// 点掉了导入出错提示（由 ReadPage 转成 Effect::ClearImport，同步清掉收集盒和书架）。
    pub clear_import: bool,
}

/// 一本书的书脊宽、书高、封面宽（逻辑像素）：宽按页数，高按书 id 在 tall 里定一个（同一本书总是同样高）。
pub fn dims(r: &ReadRule, id: Id, pages: usize) -> (f32, f32, f32) {
    let spine = (pages as f32 / 100.0 * r.per100).clamp(r.spine[0], r.spine[1]);
    let k = (id.0 % 997) as f32 / 996.0;
    let tall = r.tall[0] + (r.tall[1] - r.tall[0]) * k;
    (spine, tall, tall * r.cover)
}

/// 一排书的屏幕矩形：整排在 area 里水平居中，底站在 area 高度的 floor 处。sizes：每本此刻的 [宽, 高, 抽出]（屏幕像素）。
pub fn layout(r: &ReadRule, area: Rect, sizes: &[[f32; 3]], d: f32) -> Vec<Rect> {
    let gap = r.gap * d;
    let total: f32 = sizes.iter().map(|s| s[0]).sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32;
    let floor = area[1] + (area[3] - area[1]) * r.floor;
    let mut x = (area[0] + area[2] - total) / 2.0;
    sizes
        .iter()
        .map(|&[w, h, lift]| {
            let rect = [x, floor - h - lift, x + w, floor - lift];
            x += w + gap;
            rect
        })
        .collect()
}

/// 底色够亮就配深字（书脊、封面上的字挑 *_dark / *_light 部件）。
fn light(c: Rgba) -> bool {
    0.2126 * c.0[0] + 0.7152 * c.0[1] + 0.0722 * c.0[2] > 0.55
}

impl Shelf {
    /// 摆、画书架；返回还要不要接着画。counts：每本的页数（还没打开是 0，书脊取最窄）。
    pub fn frame(&mut self, ui: &mut Ui, f: &PageIn, books: &[Book], counts: &[usize]) -> bool {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        self.motion.reduced = f.reduced;
        let turn = theme.transition("read_turn");
        let pointer = f.input.pointer.filter(|&p| ui.top(p) == crate::layers::COVER);
        // 悬停防抖：只要指针还停在当前正翻开的那本书上（含转身期间），保持它朝前，移开才切换或转回书脊。
        let over = pointer.and_then(|p| {
            if let Some(cur) = self.hovered
                && self.rects.iter().any(|&(id, rc)| id == cur && contains(rc, p))
            {
                return Some(cur);
            }
            self.rects.iter().find(|(_, rc)| contains(*rc, p)).map(|(id, _)| *id)
        });
        self.hovered = over.filter(|id| books.iter().any(|b| b.id == *id));
        let mut sizes = Vec::new();
        let mut turns = Vec::new();
        for (b, &n) in books.iter().zip(counts) {
            let (spine, tall, cover) = dims(r, b.id, n);
            let open = self.hovered == Some(b.id);
            let target = [if open { cover } else { spine }, if open { r.lift } else { 0.0 }, 0.0, 0.0];
            let [w, lift, ..] = self.motion.drive(b.id.0 as u64, target, turn, f.now);
            // 转到哪儿了（0 = 书脊，1 = 封面）：错切和换画法按它。
            turns.push(((w - spine) / (cover - spine)).clamp(0.0, 1.0));
            sizes.push([w * d, tall * d, lift * d]);
        }
        let rects = layout(r, f.area, &sizes, d);
        self.rects = books.iter().map(|b| b.id).zip(rects.iter().copied()).collect();

        // 顶行：名字 + 本数（名字宽按字数和字号估，本数紧跟）。
        let head = theme.ui_style("read_head", &[]);
        let (hx, hy, [hw, hh]) = (f.area[0] + r.head[0] * d, f.area[1] + r.head[1] * d, head.size.map(|v| v * d));
        ui.label([hx, hy, hx + hw, hy + hh], &r.title, "read_head");
        let tx = hx + (head.title.size * r.title.chars().count() as f32 + r.tool_gap) * d;
        let count = r.count.replace("{}", &books.len().to_string());
        ui.label([tx, hy, tx + hw, hy + hh], &count, "read_count");
        // 加书钮紧跟本数；一本书也没有时，书架中央立一个空书位，点它同样加书。
        let [bw, bh] = theme.ui_style("read_open", &[]).size.map(|v| v * d);
        let bx = tx + (theme.ui_style("read_count", &[]).title.size * count.chars().count() as f32 + r.tool_gap) * d;
        ui.button_as(id("add"), [bx, hy, bx + bw, hy + bh], Some(Icon::Plus), &r.add, "read_open", Flags::default());
        if *f.import != Phase::Idle {
            let row = theme.ui_style("import_row", &[]).size[1] * d;
            let rect = [hx, hy + hh, f.area[2] - hx, hy + hh + row];
            progress_row::frame(ui, rect, &progress_row::In { theme, d, phase: f.import, verb: "导入", stop: id("import-stop"), right: false });
        }
        if books.is_empty() {
            let (w, h) = (r.slot[0] * d, r.slot[1] * d);
            let cx = (f.area[0] + f.area[2]) / 2.0;
            let floor = f.area[1] + (f.area[3] - f.area[1]) * r.floor;
            let slot = [cx - w / 2.0, floor - h, cx + w / 2.0, floor];
            ui.cursor_over(slot, Cursor::Hand);
            let (s, mut edge) = (theme.ui_style("read_slot", &[]), Vec::new());
            Pen { pencil: &theme.pencil, color: s.stroke.color.0, width: s.stroke.width * d, dpr: d, seed: 0 }.border(&mut edge, slot, s.radius * d, d, false, s.size);
            ui.prims(edge);
            if f.input.released && f.input.pointer.is_some_and(|p| contains(slot, p) && ui.top(p) == crate::layers::COVER) {
                self.pick_books();
            }
        }

        // 书站的那道软影：整排底下一条模糊的淡影。
        if let (Some(a), Some(z)) = (rects.first(), rects.last()) {
            let fl = theme.ui_style("read_floor", &[]);
            let (y, h) = (f.area[1] + (f.area[3] - f.area[1]) * r.floor, fl.size[1] * d);
            ui.prims([Prim::Shadow { rect: [a[0] - h, y - h / 4.0, z[2] + h, y + h / 4.0], radius: h / 2.0, blur: h, color: fl.fill.0 }]);
        }
        for (k, b) in books.iter().enumerate() {
            let bg = r.spines[k % r.spines.len()];
            paint(ui, theme, b, rects[k], turns[k], bg, d);
            ui.cursor_over(rects[k], Cursor::Hand);
        }

        // 悬停转成封面朝前时，底下只留轻量的页数提示（去掉「开始读」钮，改为双击任意书直接打开）。
        if let Some(k) = books.iter().position(|b| Some(b.id) == self.hovered).filter(|&k| turns[k] > 0.6) {
            let c = rects[k];
            let bh = theme.ui_style("read_open", &[]).size[1] * d;
            let y = c[3] + r.bar_gap * d;
            let label = format!("{} · 双击阅读", r.total.replace("{}", &counts[k].to_string()));
            ui.label([c[0], y, c[2], y + bh], &label, "read_count");
        }
        ui.claim(f.area);
        // 双击一本书直接打开阅读。
        if f.input.pressed
            && let Some(id) = over
        {
            if let Some((prev, at)) = self.last_click
                && prev == id
                && (f.now - at) <= DOUBLE_CLICK.as_secs_f64()
            {
                self.opened = Some(id);
                self.last_click = None;
            } else {
                self.last_click = Some((id, f.now));
            }
        }
        self.motion.sweep()
    }

    /// 开选书框（只认书架读得了的 PDF）。
    fn pick_books(&mut self) {
        self.pick.start(|d| d.add_filter("PDF", &["pdf"]).pick_files().unwrap_or_default());
    }

    /// 选完的书：交给 ReadPage 发导入（导入建书卡，书架从快照里读它）。
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        self.pick.take().filter(|f| !f.is_empty())
    }

    /// 加书钮点了开选书框；双击书返回要打开的书。
    pub fn handle(&mut self, events: &[Event], import: &Phase) -> Option<Id> {
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id("add"))) {
            self.pick_books();
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id("import-stop"))) {
            if import.running() {
                self.asks.push(Request::Stop(Kind::Import));
            } else {
                self.clear_import = true;
            }
        }
        self.opened.take()
    }
}

/// 画一本书：t < 0.5 画书脊（竖排书名、作者），之后画封面（书名、作者横排）；途中整本错切一点，左边（书脊那边）不动。
fn paint(ui: &mut Ui, theme: &Theme, b: &Book, rc: Rect, t: f32, bg: Rgba, d: f32) {
    let r = &theme.ui.read;
    let skew = -r.skew * (t * std::f32::consts::PI).sin();
    let turning = skew.abs() > 1e-3;
    if turning {
        // y' = skew·x + y + f：以左边为轴，右边往上翘一点。
        let pad = (rc[2] - rc[0]) * r.skew;
        ui.prims([Prim::Layer { clip: [rc[0], rc[1] - pad, rc[2], rc[3] + pad], alpha: 1.0, transform: [1.0, skew, 0.0, 1.0, 0.0, -skew * rc[0]] }]);
    }
    let w = rc[2] - rc[0];
    ui.prims([Prim::Fill { rect: rc, radius: theme.ui_style("read_mark", &[]).radius * d, corner: 1.0, color: bg.0 }]);
    // 圆脊：书脊整宽左亮右暗；封面只在靠书脊那一条。
    let edge = if t < 0.5 { w } else { r.spine[0] * d };
    let half = rc[0] + edge / 2.0;
    let band = |x0: f32, x1: f32, from: [f32; 4], to: [f32; 4]| Prim::Area { rings: vec![vec![[x0, rc[1]], [x1, rc[1]], [x1, rc[3]], [x0, rc[3]]]], paint: Paint::Linear { from: [x0, rc[1]], to: [x1, rc[1]], stops: [(0.0, from), (1.0, to)] } };
    let (white, black) = ([1.0, 1.0, 1.0, r.round[0]], [0.0, 0.0, 0.0, r.round[1]]);
    ui.prims([band(rc[0], half, white, [1.0, 1.0, 1.0, 0.0]), band(half, rc[0] + edge, [0.0, 0.0, 0.0, 0.0], black)]);
    let tone = if light(bg) { "dark" } else { "light" };
    if t < 0.5 {
        let part = format!("read_spine_{tone}");
        let s = theme.ui_style(&part, &[]);
        let (size, cell, top) = (s.title.size * d, s.size[0] * d, s.padding * d);
        let cx = (rc[0] + rc[2]) / 2.0;
        // 竖排：一字一格，从书顶往下，到书底留 top 为止。
        let (name, fade) = theme.shown_title(&b.title);
        for (i, ch) in name.chars().take(((rc[3] - rc[1] - 2.0 * top) / cell) as usize).enumerate() {
            let y = rc[1] + top + i as f32 * cell;
            // label 左边自己留 padding：框往左让出它，字落在书脊正中。
            ui.label_faded([cx - size / 2.0 - top, y, cx + size, y + cell], &ch.to_string(), &part, fade);
        }
    } else {
        let part = format!("read_cover_{tone}");
        let s = theme.ui_style(&part, &[]);
        let p = s.padding * d;
        // draw_spans 左右各扣一次 padding，右边直接给 rc[2] 不再重复扣；左边让出书脊弧面，高度给够以便长书名自然换行。
        let (name, fade) = theme.shown_title(&b.title);
        ui.label_faded([rc[0] + edge, rc[1] + p, rc[2], rc[3] - p], name, &part, fade);
    }
    if turning {
        ui.prims([Prim::Unlayer]);
    }
}
