//! 个人页"我"（design/ui-redesign.md「个人页规矩」，restyle-v3 S8）：右上圆钮"我"进。只摆状态，两张卡：
//! 记录（全部卡片、连续记录、本月；近一年按天的格子只用墨色深浅；各区域分段条 + 图例）、AI（本月花费、按天的柱、两种活的合计）、
//! 备份与同步主人先不做，不摆这张卡。唯一的按钮是顶行的"设置"。
//! 数据只走命令：快照一变就向命令线程要 `note_stats`、`usage_days`（ops.rs `Request::Stats`），回来读成 `MeData`（me_data.rs）。
//! 摆放在 me_layout.rs 一个函数；颜色、尺寸都取主题（[ui.me] 和 me_* 部件，区域色取各区域色板的 solid）。
//! 聊天面板和样张一样画在左边（状态归外壳，`Cx::chat`，画它用 layers.rs `chat`）；版面在它右边那块里居中，面板收起时在整个窗口里居中。

use kb_scene::{components::view::heat, draw::Rect};
use kb_theme::{NodeStyle, Theme};
use kb_ui::{Flags, Icon, Measure as _, Ui, UiState};
use winit::event::WindowEvent;

use crate::{
    chat::Intent,
    layers::{self, Pass},
    me_data::{self, MeData},
    me_layout::{self, Card, rec, side},
    measure::Measure,
    ops::{Reply, Request},
    page::{Cx, Event, Opens, Page},
};

#[derive(Default)]
pub struct MePage {
    data: MeData,
    /// 命令回的原样（`note_stats`、`usage_days`）：换主题时按它重读，区域色才跟着新主题走。
    raw: Option<(serde_json::Value, serde_json::Value)>,
    ui: UiState,
    measure: Measure,
    /// 上次要数时的快照版本：快照变了（新建了卡、AI 记了用量）再要一次。
    asked: Option<u64>,
}

fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("me").part(name)
}

impl Page for MePage {
    fn event(&mut self, cx: &mut Cx, e: Event) -> bool {
        match e {
            Event::Window(WindowEvent::CursorMoved { position, .. }, _) => {
                if let Some(l) = cx.live.as_deref_mut() {
                    l.cursor = Some([position.x, position.y]);
                }
            }
            Event::Window(WindowEvent::CursorLeft { .. }, _) => {
                if let Some(l) = cx.live.as_deref_mut() {
                    l.cursor = None;
                }
            }
            Event::Reply(Reply::Stats { notes, usage }) => {
                self.data = MeData::read(&notes, &usage, cx.theme, cx.snap);
                self.raw = Some((notes, usage));
            }
            // 区域色按主题算（me_data.rs）：主题变了用原回答重读。
            Event::Theme => {
                if let Some((notes, usage)) = &self.raw {
                    self.data = MeData::read(notes, usage, cx.theme, cx.snap);
                }
            }
            Event::Window(WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_), _) | Event::Snap => {}
            Event::Window(_, consumed) => return consumed,
            _ => return false,
        }
        true
    }

    fn frame(&mut self, cx: &mut Cx) {
        if self.asked != Some(cx.snap.rev) && cx.out.send(Request::Stats) {
            self.asked = Some(cx.snap.rev);
        }
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let input = l.uin.take();
        let dpr = l.stage.view.dpr as f32;
        let win = [l.stage.view.size[0] as f32, l.stage.view.size[1] as f32];
        let pass = Pass { theme, input: &input, dpr, now, reduced: crate::os_motion::reduced(), win, search: None, zen: false };
        let (data, measure, pane) = (&self.data, &mut self.measure, &mut *cx.chat);
        let area = layers::board_area(theme, pane.side(theme), win, dpr);
        let (fields, out) = layers::run(&pass, &mut self.ui, cx.nav, |ui| {
            draw(ui, theme, data, area, win, dpr, measure);
            layers::chat(ui, pane, snap, theme, win, dpr)
        });
        let settings = out.events.iter().any(|e| matches!(e, kb_ui::Event::Clicked(i) if *i == id("settings")));
        let mut send_key = false;
        let (egui, again) = l.egui.run(&l.window, (out.cursor, out.cursor_held), |ctx| send_key = cx.chat.fields(ctx, &fields, theme, dpr));
        // 聊天里点了白板上的东西：回白板去（外壳切页面）。
        let goto = cx.chat.finish(cx.out, &out, send_key, self.ui.link_at(), || None).into_iter().find_map(|it| match it {
            Intent::Jump(n) => Some(Opens::Jump(n)),
            Intent::Focus(r) => Some(Opens::Focus(r)),
            // 演示条（点板名或点一步）：回白板打开那块板（框走 camera.rs `open`，根空间的白板聚焦那块区域）。
            Intent::Demo(b) | Intent::Step { board: b, .. } => kb_domain::board::space(snap, b).map(|(sp, _)| match sp {
                kb_domain::board::Space::Frame { frame, .. } => Opens::Demo(frame),
                kb_domain::board::Space::Root(r) => Opens::Focus(r),
            }),
            _ => None,
        });
        cx.open = cx.nav.clicked(&out.events).or(settings.then_some(Opens::Settings)).or(goto);
        // 全局状态条上的撤销图标：等于 Ctrl+Z。
        if cx.nav.notice.undo_clicked(&out.events) {
            cx.out.send(Request::Undo);
        }
        let presented = l.surface.present(&out.list, egui);
        let retry = (!presented).then_some(std::time::Duration::from_millis(16));
        let notice = cx.nav.notice.wake(theme);
        l.next_repaint = [again, retry, notice].into_iter().flatten().min().map(|d| std::time::Instant::now() + d);
        if out.animating || cx.chat.busy() {
            l.window.request_redraw();
        }
    }

    fn wants_board(&self) -> bool {
        false
    }

    /// 搜索、设置、＋都住在白板页面里：这一页没有，外壳回白板做。
    fn open(&mut self, _: Opens, _: &Theme, _: &kb_domain::Snapshot) -> bool {
        false
    }

    fn quit(&mut self, _: &Theme, _: &kb_domain::Snapshot) -> Vec<Request> {
        Vec::new()
    }
}

/// 画整页（窗口和截图共用）；"设置"点了发 Clicked(id("settings"))。
pub fn draw(ui: &mut Ui, theme: &Theme, data: &MeData, area: Rect, win: [f32; 2], d: f32, m: &mut Measure) {
    let top = layers::nav_strip(theme, win, d)[3];
    ui.surface(id("bg"), [0.0, 0.0, win[0], win[1]], "me_page");
    let view = [area[0], top, area[2], area[3]];
    let height = me_layout::place(theme, view, data.regions.len(), d).height;
    ui.layer(layers::PAGE, |ui| {
        ui.scroll(id("scroll"), view, height, |ui, dy| {
            let g = me_layout::place(theme, [view[0], view[1] - dy, view[2], view[3]], data.regions.len(), d);
            ui.label(g.name, "我", "me_name");
            ui.button(id("settings"), g.settings, Some(Icon::Settings), "设置", Flags::default());
            let mut pen = Pen { theme, d, m };
            pen.record(ui, &g.rec, data);
            pen.ai(ui, &g.ai, data);
        });
    });
}

/// 画卡的那几样：主题、缩放、量字宽。
struct Pen<'a> {
    theme: &'a Theme,
    d: f32,
    m: &'a mut Measure,
}

impl Pen<'_> {
    fn px(&self, v: f32) -> f32 {
        v * self.d
    }

    /// 一行字在部件 part 下有多宽（物理像素）。
    fn width(&mut self, text: &str, part: &str) -> f32 {
        let t = self.theme.ui_style(part, &[]).title;
        self.m.width(text, kb_ui::font_of(&t, &self.theme.global.font), t.size, t.weight, t.tracking) * self.d
    }

    /// 一行字靠右放在 r 里。框往右多给一个字宽：量出来的宽和排出来的差一点时，排版会把末尾的字挤掉（截图里"11 月"只剩"11"）。
    fn right(&mut self, ui: &mut Ui, r: Rect, text: &str, part: &str) {
        let w = self.width(text, part);
        ui.label([r[2] - w, r[1], r[2] + w, r[3]], text, part);
    }

    /// 一组数：数字 + 单位（角注，和数字的字身底对齐），下面一行名字；左下角在 (x, bottom)。返回占的宽。
    fn number(&mut self, ui: &mut Ui, x: f32, bottom: f32, value: &str, unit: &str, label: &str, part: &str) -> f32 {
        let me = &self.theme.ui.me;
        let (meta, num) = (me_layout::line(self.theme, "me_meta", self.d), me_layout::line(self.theme, part, self.d));
        let label_r = [x, bottom - meta, x + self.width(label, "me_meta"), bottom];
        ui.label(label_r, label, "me_meta");
        let vw = self.width(value, part);
        let nr = [x, label_r[1] - self.px(me.label_gap) - num, x + vw, label_r[1] - self.px(me.label_gap)];
        ui.label(nr, value, part);
        // 字身底：行框底减去行高多出来的一半（数字和角注的行高不同，按各自的字号对齐到同一条线）。
        let foot = |part: &str, h: f32| {
            let t = self.theme.ui_style(part, &[]).title;
            h - (h - t.size * self.d) / 2.0
        };
        let ub = nr[1] + foot(part, num) + meta - foot("me_meta", meta);
        let uw = self.width(unit, "me_meta");
        let ux = nr[2] + self.px(me.unit_gap);
        if !unit.is_empty() {
            ui.label([ux, ub - meta, ux + uw, ub], unit, "me_meta");
        }
        (vw + if unit.is_empty() { 0.0 } else { self.px(me.unit_gap) + uw }).max(label_r[2] - x)
    }

    fn record(&mut self, ui: &mut Ui, c: &Card, data: &MeData) {
        let me = &self.theme.ui.me;
        ui.surface(id("rec"), c.frame, "me_card");
        let nums = c.rows[rec::NUMS];
        let mut x = nums[0];
        let total = me_data::thousands(data.total);
        for (value, unit, label, part) in [(total.as_str(), "张", "全部卡片", "me_big"), (&data.streak.to_string(), "天", "连续记录", "me_num"), (&data.month.to_string(), "张", "本月", "me_num")] {
            x += self.number(ui, x, nums[3], value, unit, label, part) + self.px(me.nums_gap);
        }
        self.grid(ui, c.rows[rec::MONTHS], c.rows[rec::GRID], data);
        if let (Some(&split), Some(&legend)) = (c.rows.get(rec::SPLIT), c.rows.get(rec::LEGEND)) {
            self.regions(ui, split, legend, data);
        }
    }

    /// 近一年的格子：一列一周、周一在上，最后一列排到今天；每月 1 号所在的列顶上标月份。
    fn grid(&mut self, ui: &mut Ui, months: Rect, grid: Rect, data: &MeData) {
        let me = &self.theme.ui.me;
        let (weeks, gap) = (me.weeks as usize, self.px(me.cell_gap));
        let cell = (grid[2] - grid[0] - (weeks as f32 - 1.0) * gap) / weeks as f32;
        let looks: Vec<[NodeStyle; 2]> = ["0", "1", "2", "3", "4"].iter().map(|l| [self.theme.ui_style("me_cell", &[l]), self.theme.ui_style("me_cell", &[l, "now"])]).collect();
        let (cells, marks) = heat::cells(&data.heat, [grid[0], grid[1]], cell, gap, weeks, &me.levels);
        for (i, c) in cells.iter().enumerate() {
            ui.styled(id("cell").child(i), c.rect, &looks[c.level][usize::from(c.now)]);
        }
        for (x, month) in marks {
            ui.label([x, months[1], months[2], months[3]], &format!("{month} 月"), "me_meta");
        }
    }

    /// 各区域：分段条（段宽按张数）+ 几列图例（页签 + 名字 + 张数）。
    fn regions(&mut self, ui: &mut Ui, split: Rect, legend: Rect, data: &MeData) {
        let me = &self.theme.ui.me;
        let sum: u64 = data.regions.iter().map(|r| r.count).sum::<u64>().max(1);
        let gaps = self.px(me.split_gap) * (data.regions.len() as f32 - 1.0);
        let room = split[2] - split[0] - gaps;
        let (bar, tab) = (self.theme.ui_style("me_split", &[]), self.theme.ui_style("me_split", &["tab"]));
        let cols = me.legend_cols.max(1.0) as usize;
        let col_w = (legend[2] - legend[0] - self.px(me.legend_gap) * (cols as f32 - 1.0)) / cols as f32;
        let row = self.px(me.legend_row);
        let mut x = split[0];
        for (i, r) in data.regions.iter().enumerate() {
            let paint = |s: &NodeStyle| NodeStyle { fill: r.color.unwrap_or(s.fill), ..s.clone() };
            let w = room * r.count as f32 / sum as f32;
            ui.styled(id("seg").child(i), [x, split[1], x + w, split[3]], &paint(&bar));
            x += w + self.px(me.split_gap);
            let (cx, cy) = (legend[0] + (i % cols) as f32 * (col_w + self.px(me.legend_gap)), legend[1] + (i / cols) as f32 * row);
            let [tw, th] = me.tab.map(|v| self.px(v));
            let mid = cy + row / 2.0;
            ui.styled(id("tab").child(i), [cx, mid - th / 2.0, cx + tw, mid + th / 2.0], &paint(&tab));
            let text = [cx + tw + self.px(me.tab_gap), cy, cx + col_w, cy + row];
            ui.label(text, &r.name, "me_legend");
            self.right(ui, text, &r.count.to_string(), "me_meta");
        }
    }

    /// AI：标题 + 月份，本月花费，按天的柱（整理垫底、对话叠上，柱高按本月最高的一天），两行合计。
    fn ai(&mut self, ui: &mut Ui, c: &Card, data: &MeData) {
        let me = &self.theme.ui.me;
        ui.surface(id("ai"), c.frame, "me_card");
        let head = c.rows[side::HEAD];
        ui.label(head, "AI", "me_head");
        if data.month_no() > 0 {
            self.right(ui, head, &format!("{} 月", data.month_no()), "me_meta");
        }
        let num = c.rows[side::NUM];
        self.number(ui, num[0], num[3], &format!("${:.2}", data.month_cost()), "", "本月花费", "me_num");
        let bars = c.rows[side::BARS];
        let days = data.spend.len().max(1);
        let gap = self.px(me.bar_gap);
        let w = (bars[2] - bars[0] - gap * (days as f32 - 1.0)) / days as f32;
        let top = data.spend.iter().flatten().map(|s| s[0] + s[1]).fold(0.0, f64::max);
        let h = bars[3] - bars[1];
        for (i, s) in data.spend.iter().enumerate() {
            let x = bars[0] + i as f32 * (w + gap);
            let Some([chat, routine]) = *s else {
                ui.surface(id("stub").child(i), [x, bars[3] - self.px(me.bar_stub), x + w, bars[3]], "me_stub");
                continue;
            };
            if top <= 0.0 {
                continue;
            }
            let (hr, hc) = ((routine / top) as f32 * h, (chat / top) as f32 * h);
            let seam = if hr > 0.0 && hc > 0.0 { self.px(me.bar_seam) } else { 0.0 };
            ui.surface(id("routine").child(i), [x, bars[3] - hr, x + w, bars[3]], "me_routine");
            ui.surface(id("chat").child(i), [x, bars[3] - hr - seam - hc, x + w, bars[3] - hr - seam], "me_chat");
        }
        let rows = c.rows[side::ROWS];
        let row = self.px(me.row);
        for (k, (name, part)) in [("对话", "me_chat"), ("每日整理", "me_routine")].into_iter().enumerate() {
            let y = rows[1] + k as f32 * (row + self.px(me.row_gap));
            let r = [rows[0], y, rows[2], y + row];
            let dot = self.px(me.dot);
            let mid = y + row / 2.0;
            let s = self.theme.ui_style(part, &["dot"]);
            ui.styled(id("dot").child(k), [r[0], mid - dot / 2.0, r[0] + dot, mid + dot / 2.0], &s);
            let t = &data.tasks[k];
            let nx = r[0] + dot + self.px(me.row_gap);
            ui.label([nx, y, r[2], y + row], name, "me_row");
            let sx = nx + self.width(name, "me_row") + self.px(me.row_gap);
            ui.label([sx, y, r[2], y + row], &format!("{} 次 · {} token", t.requests, me_data::short(t.tokens)), "me_meta");
            self.right(ui, r, &format!("${:.2}", t.cost), "me_meta");
        }
    }
}

