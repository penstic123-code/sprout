//! 全局独立置顶速记小窗（「速记」）：系统热键（默认 `Ctrl+Alt+N`，可在设置页改）随时呼出，不拉起主窗口、不挡正在看的网页或视频。
//! 一张暖白纸面：顶栏可按住拖动、可关闭；中间是开窗即聚焦的多行输入框（首行作标题，余下作正文，空白不建卡）；
//! 支持 `Ctrl+V` 贴截图或文件、拖入文件、或点回形针选附件（底部列出可移除的附件小片）；
//! 左下角可切换落点（默认「收集盒」，也可直接投进主地图或任意白板）；`Ctrl+Enter`、Ctrl+S、右上角关闭或 `Esc` 一键落库并收起小窗，焦点立刻交还给刚才的软件。

use std::{
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

use egui::{Id as EguiId, TextEdit};
use kb_domain::{Id, Snapshot, board};
use kb_scene::draw::{Align, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Event as UiEvent, Flags, Icon, Id as UiId, Input, Output, Ui, UiState};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId, WindowLevel},
};

use crate::{
    board_picker,
    egui_layer::{Egui, bare, color32, field, focus_once},
    image_pick::FilePick,
    layers,
    measure::Measure,
    ops::Request,
    page::Outbox,
    paint,
    pop_menu::{self, PopMenu, Row},
    surface::Surface,
    tree_rows::TreeNode,
    ui_input::UiInput,
};

/// 速记落到哪里。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickDest {
    /// 收集盒（只建卡，不摆上白板）。
    Inbox,
    /// 主地图。
    Main,
    /// 指定子白板或独立地图（框实例 id + 显示名）。
    Board(Id, String),
}

impl QuickDest {
    pub fn label(&self, snap: &Snapshot) -> String {
        match self {
            Self::Inbox => "收集盒".into(),
            Self::Main => board::main_name(snap).into(),
            Self::Board(id, fallback) => board::space(snap, *id)
                .map_or_else(|| fallback.clone(), |(_, name)| board_picker::shown(snap, &name).to_string()),
        }
    }

    pub fn target_arg(&self, snap: &Snapshot, default_board: &str) -> Option<String> {
        match self {
            Self::Inbox => None,
            Self::Main => Some(default_board.to_string()),
            Self::Board(id, _) => board::space(snap, *id).map(|_| id.to_string()),
        }
    }

    /// 重试时恢复这一条自己的去向。白板已经被删时，与目标菜单一样退回收集盒。
    fn restore(target: Option<&str>, snap: &Snapshot, default_board: &str) -> Self {
        match target {
            Some(t) if t == default_board => Self::Main,
            Some(t) => t.parse::<Id>().ok()
                .and_then(|id| board::space(snap, id).map(|(_, name)| Self::Board(id, name.to_string())))
                .unwrap_or(Self::Inbox),
            None => Self::Inbox,
        }
    }
}

/// 速记卡片的内容与交互状态（独立窗口与离屏截图共用同一份状态和画法）。
pub struct QuickState {
    pub text: String,
    pub files: Vec<PathBuf>,
    pub dest: QuickDest,
    pub fresh: bool,
    /// 刚刚拦截了一次媒体粘贴，下一趟 egui 丢掉它同时塞进来的文字。
    drop_paste_text: bool,
    pub hover_files: Vec<PathBuf>,
    recovered: bool,
    pub ui: UiState,
    pub measure: Measure,
    menu: PopMenu<QuickDest, ()>,
    picker: FilePick,
    /// 会话代号（每次提交收起递增），与在途 `QuickPaste` 票号配对防止异步贴图串场。
    epoch: u64,
    pending_pastes: Vec<(crate::ops::Ticket, u64)>,
    deferred_save: std::collections::BTreeMap<u64, (String, Vec<PathBuf>, Option<String>)>,
}

impl Default for QuickState {
    fn default() -> Self {
        Self {
            text: String::new(),
            files: Vec::new(),
            dest: QuickDest::Inbox,
            fresh: true,
            drop_paste_text: false,
            hover_files: Vec::new(),
            recovered: false,
            ui: UiState::default(),
            measure: Measure::default(),
            menu: PopMenu::new("quick_dest_menu"),
            picker: FilePick::default(),
            epoch: 0,
            pending_pastes: Vec::new(),
            deferred_save: Default::default(),
        }
    }
}

/// 一帧画完后交给窗口外壳执行的动作。
pub struct QuickFrame {
    pub out: Output,
    pub text_rect: Rect,
    /// kb-ui 的浮层在输入框之上，坐标为物理像素。
    cover: Option<Rect>,
    pub drag_window: bool,
    pub open_picker: bool,
    pub commit_and_hide: bool,
}

impl QuickFrame {
    /// 输入层最后绘制。只裁掉浮层遮住的部分，不改变换行、选区和滚动位置。
    pub fn clip_editor(&self, frame: &mut crate::egui_layer::EguiFrame) {
        let points = |r: Rect| {
            let [l, t, r, b] = r.map(|x| x / frame.ppp);
            egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
        };
        let area = points(self.text_rect);
        let cover = self.cover.map(points);
        for mut p in std::mem::take(&mut frame.prims) {
            let r = area.intersect(p.clip_rect);
            if !r.is_positive() { continue; }
            let Some(c) = cover.map(|c| r.intersect(c)).filter(|c| c.is_positive()) else {
                p.clip_rect = r;
                frame.prims.push(p);
                continue;
            };
            for (l, t, right, b) in [
                (r.left(), r.top(), r.right(), c.top()),
                (r.left(), c.bottom(), r.right(), r.bottom()),
                (r.left(), c.top(), c.left(), c.bottom()),
                (c.right(), c.top(), r.right(), c.bottom()),
            ] {
                if right > l && b > t {
                    p.clip_rect = egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(right, b));
                    frame.prims.push(p.clone());
                }
            }
        }
    }
}

fn qid(part: &str) -> UiId {
    UiId::new("quick").part(part)
}

impl QuickState {
    pub fn has_draft(&self) -> bool {
        !self.text.trim().is_empty() || !self.files.is_empty()
    }

    pub fn add_files(&mut self, incoming: impl IntoIterator<Item = PathBuf>) {
        for f in incoming {
            if !self.files.contains(&f) {
                self.files.push(f);
            }
        }
    }

    /// 取走当前草稿拼成一次 `Request::QuickSave`，并清空文字与附件（保留上次选中的目标白板，连记多条更顺手）。
    pub fn take_save(&mut self, snap: &Snapshot, default_board: &str) -> Option<Request> {
        let text = std::mem::take(&mut self.text);
        let files = std::mem::take(&mut self.files);
        self.hover_files.clear();
        self.menu.close();
        self.drop_paste_text = false;
        self.fresh = true;
        self.recovered = false;
        self.ui = UiState::default();
        let target = self.dest.target_arg(snap, default_board);
        let current = self.epoch;
        self.epoch = self.epoch.wrapping_add(1);
        if self.pending_pastes.iter().any(|&(_, draft)| draft == current) {
            // 只粘贴了一张图、图还没回来，也要记住这条笔记自己的位置。
            self.deferred_save.insert(current, (text, files, target));
            return None;
        }
        (!text.trim().is_empty() || !files.is_empty()).then_some(Request::QuickSave { text, files, target })
    }

    /// 粘贴的结果只补到发起粘贴的那一条。关闭后等同一条的所有附件都到齐再保存。
    fn pasted(&mut self, ticket: crate::ops::Ticket, files: &[PathBuf]) -> Option<Request> {
        let idx = self.pending_pastes.iter().position(|&(t, _)| t == ticket)?;
        let (_, draft) = self.pending_pastes.swap_remove(idx);
        if draft == self.epoch {
            self.add_files(files.iter().cloned());
            return None;
        }
        let (_, attached, _) = self.deferred_save.get_mut(&draft)?;
        for file in files {
            if !attached.contains(file) { attached.push(file.clone()); }
        }
        if self.pending_pastes.iter().any(|&(_, g)| g == draft) { return None; }
        let (text, files, target) = self.deferred_save.remove(&draft)?;
        (!text.trim().is_empty() || !files.is_empty()).then_some(Request::QuickSave { text, files, target })
    }

    /// 打开落点菜单（收集盒 + 主地图 + 树上的子白板 / 独立地图）；超长时在同一列滚动，不把窗口撑宽。
    pub fn open_dest_menu(&mut self, snap: &Snapshot, btn: Rect, d: f32) {
        if self.menu.is_open() {
            self.menu.close();
            return;
        }
        let mut rows = vec![
            Row {
                act: QuickDest::Inbox,
                icon: Some(Icon::Inbox),
                label: "收集盒".into(),
                selected: self.dest == QuickDest::Inbox,
            },
        ];
        for root in board_picker::forest(snap, None) {
            collect_dest_rows(&root, 0, &self.dest, &mut rows);
        }
        let cols = pop_menu::column(rows);
        let pad = 4.0 * d;
        self.menu.open([btn[0], btn[1] - pad, btn[0], btn[1] - pad], cols, None, ());
        self.menu.opener(btn);
    }

    /// 画一帧 kb-ui（独立副窗与离屏截图共用这一条路）。
    pub fn frame(&mut self, theme: &Theme, snap: &Snapshot, input: &Input, win: [f32; 2], d: f32, now: f64, reduced: bool) -> QuickFrame {
        if let Some(picked) = self.picker.take() {
            self.add_files(picked);
            self.fresh = true;
        }
        // 目标白板如果已被删掉，自动退回收集盒。
        if let QuickDest::Board(id, _) = &self.dest
            && board::space(snap, *id).is_none()
        {
            self.dest = QuickDest::Inbox;
        }

        let header = if self.recovered { "未保存 · 请检查后重试" } else if self.has_draft() { "速记 · 关闭即保存" } else { "速记" };
        let mut text_rect = [0.0; 4];
        let mut dest_btn = [0.0; 4];
        let mut cover = None;
        let has_draft = self.has_draft();
        let Self { ui: ui_state, measure, menu, files, hover_files, dest, .. } = self;
        let (_, out) = layers::run_bare(theme, ui_state, input, d, now, reduced, |ui| {
            let panel = [0.0, 0.0, win[0], win[1]];
            let qs = theme.ui_style("quick_memo", &[]);
            let (pad, head_h, foot_h, gap) = (qs.padding * d, qs.band * d, qs.lift * d, qs.gap * d);

            ui.layer(layers::PAGE, |ui| {
                // 整窗本身就是这张纸：先铺满象牙纸底色，四角不露桌面色边角。
                ui.prims([kb_scene::draw::Prim::Fill { rect: panel, radius: 0.0, corner: 1.0, color: qs.fill.0 }]);

                // 顶栏：左侧芽图标 + 「速记」，右侧安静平放的关闭钮，中间整段拖拽带。
                let icon_sz = ui.size("icon_button");
                let head_y = (head_h - icon_sz[1]) * 0.5;
                let close_r = [win[0] - pad * 0.5 - icon_sz[0], head_y, win[0] - pad * 0.5, head_y + icon_sz[1]];
                let sprout_s = ui.size("icon")[0];
                let sy = (head_h - sprout_s) * 0.5;
                let sprout_r = [pad, sy, pad + sprout_s, sy + sprout_s];
                ui.icon(sprout_r, Icon::Sprout, "quick_memo_chip");

                let mut head_text = Vec::new();
                let label_y = paint::mid_y([0.0, 0.0, win[0], head_h], &qs.tag, d);
                paint::text(
                    &mut head_text,
                    theme,
                    [sprout_r[2] + gap * 0.5, label_y],
                    (close_r[0] - sprout_r[2] - gap).max(0.0),
                    header,
                    &qs.tag,
                    d,
                    Align::Start,
                );
                ui.prims(head_text);

                let drag_r = [0.0, 0.0, (close_r[0] - gap * 0.5).max(0.0), head_h];
                ui.hit(qid("drag"), drag_r, "hit", Flags::default(), Cursor::Grab);
                ui.icon_button(qid("close"), close_r, Icon::Close, Flags::default());

                // 底栏：左侧目标落点选择钮，接着回形针附件钮，右侧保存完成钮。
                let foot_top = (win[1] - foot_h).max(head_h);
                ui.prims([kb_scene::draw::Prim::Fill {
                    rect: [pad, foot_top, win[0] - pad, foot_top + d.max(1.0)],
                    radius: 0.0,
                    corner: 1.0,
                    color: qs.stroke.color.0,
                }]);

                let btn_h = ui.size("button")[1];
                let by = foot_top + (foot_h - btn_h) * 0.5;
                let save_w = ui.labelled_width("ink_button", "保存");
                let save_r = [win[0] - pad - save_w, by, win[0] - pad, by + btn_h];
                ui.button_as(
                    qid("save"),
                    save_r,
                    Some(Icon::Check),
                    "保存",
                    "ink_button",
                    Flags { selected: false, disabled: !has_draft },
                );

                // 附件小片行（有粘贴图片或文件时排在底栏上方）。
                let body_top = head_h + gap * 0.5;
                let mut body_bottom = foot_top - gap;
                let mut overflow = false;
                if !files.is_empty() {
                    let shelf = [pad, body_top + qs.title.line(d) * 2.0 + gap, win[0] - pad, body_bottom];
                    let (top, tag, more) = draw_file_chips(ui, theme, files, shelf, d, measure);
                    cover = tag;
                    overflow = more;
                    body_bottom = top - gap;
                }
                text_rect = [pad, body_top, (win[0] - pad).max(pad + 1.0), body_bottom.max(body_top + 1.0)];

                // 有看不见的附件时，在回形针旁给出总数，不额外加按钮。
                let count = files.len().to_string();
                let mut clip_sz = ui.size("icon_button");
                if overflow { clip_sz[0] = ui.labelled_width("chat_tool_button", &count); }
                let dest_label = dest.label(snap);
                let arrow_w = ui.size("icon")[0];
                let dest_pad = theme.ui_style("button", &[]).padding * d;
                let max_dest_w = (save_r[0] - pad - clip_sz[0] - gap * 2.0).max(btn_h);
                let dest_w = (dest_pad * 2.0 + arrow_w * 2.0 + dest_pad + ui.text_width("button", &dest_label)).min(max_dest_w);
                dest_btn = [pad, by, pad + dest_w, by + btn_h];
                draw_dest_trigger(ui, qid("dest"), dest_btn, dest, &dest_label, menu.is_open());

                let cy = foot_top + (foot_h - clip_sz[1]) * 0.5;
                let clip_r = [dest_btn[2] + gap, cy, dest_btn[2] + gap + clip_sz[0], cy + clip_sz[1]];
                if overflow {
                    ui.button_as(qid("clip"), clip_r, Some(Icon::Clip), &count, "chat_tool_button", Flags::default());
                } else {
                    ui.icon_button(qid("clip"), clip_r, Icon::Clip, Flags::default());
                }
                let hint = if overflow { "添加附件 · 上方可滚动" } else { "添加附件" };
                let at = [(clip_r[0] + clip_r[2]) * 0.5, clip_r[1] - gap * 0.5];
                cover = ui.hover_tag_rect(qid("clip_tag"), clip_r, at, hint, "toolbar_tag", measure).or(cover);

                // 外轮廓发丝细边（无系统边框时在浅色与深色背景上都能干净托出纸边）。
                let mut border = Vec::new();
                let mut frame_style = qs.clone();
                frame_style.radius = 0.0;
                paint::outline(&mut border, theme, panel, &frame_style, d);
                ui.prims(border);
            });

            menu.frame(ui, theme, d, [0.0, head_h, win[0], dest_btn[1] - gap / 2.0]);
            if !hover_files.is_empty() {
                // 拖进速记的文件是当前笔记的附件，保留底栏所选的保存位置。
                ui.layer(layers::DROP, |ui| {
                    ui.surface(qid("drop"), text_rect, "import_well");
                    ui.label_centered(text_rect, &format!("添加 {} 个附件", hover_files.len()), "quick_memo");
                });
                cover = Some(text_rect);
            } else {
                cover = menu.rect().or(cover);
            }
        });

        let mut res = QuickFrame { out, text_rect, cover, drag_window: false, open_picker: false, commit_and_hide: false };

        if let Some((picked, ())) = self.menu.handle(&res.out.events) {
            self.dest = picked;
            self.fresh = true;
        }
        let reopened = self.menu.take_opener_press();

        if input.pressed
            && !self.menu.is_open()
            && input.pointer.is_some_and(|p| self.ui.top(p) == layers::PAGE && p[1] <= theme.ui_style("quick_memo", &[]).band * d && p[0] < win[0] - theme.ui_style("quick_memo", &[]).padding * d - theme.ui_style("icon_button", &[]).size[0] * d)
        {
            res.drag_window = true;
        }

        for e in &res.out.events {
            if let UiEvent::Clicked(i) = *e {
                if i == qid("close") || i == qid("save") {
                    res.commit_and_hide = true;
                } else if i == qid("clip") {
                    res.open_picker = true;
                } else if i == qid("dest") && !reopened {
                    self.open_dest_menu(snap, dest_btn, d);
                } else {
                    for k in 0..self.files.len() {
                        if i == qid("file").child(k).part("x") {
                            self.files.remove(k);
                            self.fresh = true;
                            break;
                        }
                    }
                }
            }
        }
        if res.out.escape {
            res.commit_and_hide = true;
        }
        res
    }

    /// 先处理本帧已排队的文字和输入法提交，再由窗口外壳统一保存。
    pub(crate) fn show_editor(&mut self, ctx: &egui::Context, rect: Rect, theme: &Theme, dpr: f32) {
        if std::mem::take(&mut self.drop_paste_text) {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
        let qs = theme.ui_style("quick_memo", &[]);
        let t = qs.title;
        let hint_c = qs.tag.color.0;
        let r = rect.map(|v| v / dpr);
        let (w, h) = ((r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0));
        let text = &mut self.text;
        let resp = field(ctx, "quick-memo-area", [r[0], r[1]], t.color.0, t.size, t.weight, |ui| {
            // 字形、字号和行距都沿用主题，避免系统缩放让正文挤成一团。
            let font = ui.style().override_font_id.clone().expect("field 已指定字体");
            let row_h = ui.fonts_mut(|f| f.row_height(&font));
            ui.spacing_mut().extra_text_line_spacing = (t.line(1.0) - row_h).max(0.0);
            let mut inner = None;
            egui::ScrollArea::vertical()
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let edit = bare(TextEdit::multiline(text))
                        .font(font.clone())
                        .desired_width(w)
                        .desired_rows(4)
                        .hint_text(egui::RichText::new("第一行作标题，也可粘贴图片").font(font.clone()).color(color32([hint_c[0], hint_c[1], hint_c[2], hint_c[3] * 0.65])))
                        .id(EguiId::unique("quick-memo-edit"));
                    inner = Some(ui.add(edit));
                });
            inner.expect("输入框已画")
        });
        focus_once(&resp, &mut self.fresh);
    }
}

fn collect_dest_rows(node: &TreeNode<board_picker::Key>, depth: usize, current: &QuickDest, out: &mut Vec<Row<QuickDest>>) {
    let prefix = "　".repeat(depth.min(3));
    let label = format!("{prefix}{}", node.name);
    let act = match node.key {
        board_picker::Key::Main => Some(QuickDest::Main),
        board_picker::Key::Board(id) => Some(QuickDest::Board(id, node.name.clone())),
        _ => None,
    };
    if let Some(act) = act {
        let selected = match (&act, current) {
            (QuickDest::Main, QuickDest::Main) => true,
            (QuickDest::Board(a, _), QuickDest::Board(b, _)) => a == b,
            _ => false,
        };
        out.push(Row {
            act,
            icon: Some(if depth == 0 { Icon::Board } else { Icon::Frame }),
            label,
            selected,
        });
    }
    for kid in &node.kids {
        collect_dest_rows(kid, depth + 1, current, out);
    }
}

fn draw_dest_trigger(ui: &mut Ui, id: UiId, rect: Rect, dest: &QuickDest, label: &str, open: bool) {
    let icon = match dest {
        QuickDest::Inbox => Icon::Inbox,
        QuickDest::Main => Icon::Board,
        QuickDest::Board(..) => Icon::Frame,
    };
    ui.drop_trigger_icon(id, rect, Some(icon), label, open, false);
}

/// 优先保留扩展名，再尽量保留文件名开头。末尾的格式对识别粘贴图片与文档很重要。
fn attachment_label(name: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    if fits(name) { return name.to_owned(); }
    let (stem, suffix) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |at| name.split_at(at));
    // 末尾编号能区分同一批截图，例如「粘贴 2026-12-14 2130.png」。
    let prefix = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = &stem[prefix.len()..];
    let numbered = !number.is_empty() && !prefix.is_empty() && fits(&format!("{}…{number}{suffix}", prefix.chars().next().unwrap()));
    let (stem, suffix) = if numbered { (prefix, &name[prefix.len()..]) } else { (stem, suffix) };
    let tail = if fits(&format!("…{suffix}")) { suffix } else { "" };
    let mut label = format!("…{tail}");
    for (at, _) in stem.char_indices().skip(1).chain(std::iter::once((stem.len(), ' '))) {
        let next = format!("{}…{tail}", &stem[..at]);
        if !fits(&next) { break; }
        label = next;
    }
    label
}

/// 附件不够一行时换行。最多占两行，超出后在附件区内滚动，每个文件都能找到、移除。
fn draw_file_chips(ui: &mut Ui, theme: &Theme, files: &[PathBuf], area: Rect, d: f32, m: &mut Measure) -> (f32, Option<Rect>, bool) {
    let cs = theme.ui_style("quick_memo_chip", &[]);
    let xs = theme.ui_style("chat_chip_x", &[]);
    let (pad, gap, max_w, h) = (cs.padding * d, cs.band * d, cs.size[0] * d, cs.size[1] * d);
    let (xw, xh) = (xs.size[0] * d, xs.size[1] * d);
    let icon_w = ui.size("icon")[0];
    let max_w = if files.len() > 1 { max_w.min((area[2] - area[0] - gap) / 2.0) } else { max_w };
    let mut chips = Vec::new();
    let (mut x, mut y) = (area[0], 0.0);
    for f in files {
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "附件".into());
        let tw = ui.text_width("quick_memo_chip", &name);
        let w = (pad * 2.0 + icon_w + gap * 2.0 + tw + xw).min(max_w).min(area[2] - area[0]);
        if x > area[0] && x + w > area[2] {
            x = area[0];
            y += h + gap;
        }
        chips.push((name, [x, y, x + w, y + h]));
        x += w + gap;
    }
    let content = y + h;
    let two_rows = 2.0 * h + gap;
    let view = if area[3] - area[1] >= two_rows { content.min(two_rows) } else { h };
    let row = [area[0], area[3] - view, area[2], area[3]];
    let mut tag = None;
    ui.claim(row);
    ui.scroll(qid("files"), row, content, |ui, dy| {
        for (k, (name, rect)) in chips.iter().enumerate() {
            let r = [rect[0], rect[1] + row[1] - dy, rect[2], rect[3] + row[1] - dy];
            if r[3] <= row[1] || r[1] >= row[3] { continue; }
            ui.surface(qid("file").child(k), r, "quick_memo_chip");
            let mut chip_border = Vec::new();
            paint::outline(&mut chip_border, theme, r, &cs, d);
            ui.prims(chip_border);
            let icon = match kb_domain::media::Media::of(name) {
                Some(kb_domain::media::Media::Image) => Icon::Image,
                Some(kb_domain::media::Media::Audio) => Icon::Mic,
                _ => Icon::Clip,
            };
            let iy = (r[1] + r[3] - icon_w) * 0.5;
            ui.icon([r[0] + pad, iy, r[0] + pad + icon_w, iy + icon_w], icon, "quick_memo_chip");
            let xy = (r[1] + r[3] - xh) * 0.5;
            let xr = [r[2] - pad - xw, xy, r[2] - pad, xy + xh];
            let mut text_out = Vec::new();
            let ty = paint::mid_y(r, &cs.title, d);
            let left = r[0] + pad + icon_w + gap;
            let available = (xr[0] - gap - left).max(0.0);
            let label = attachment_label(name, |s| ui.text_width("quick_memo_chip", s) <= available);
            paint::text(&mut text_out, theme, [left, ty], available, &label, &cs.title, d, Align::Start);
            ui.prims(text_out);
            if label != *name {
                let hover = [r[0], r[1], xr[0], r[3]];
                let at = [(row[0] + row[2]) * 0.5, row[1] - gap];
                tag = ui.hover_tag_rect(qid("file").child(k).part("name"), hover, at, name, "toolbar_tag", m).or(tag);
            }
            ui.icon_button_as(qid("file").child(k).part("x"), xr, Icon::Close, "chat_chip_x", Flags::default());
        }
    });
    (row[1], tag, content > view)
}

/// 真实运行时的独立置顶速记 OS 副窗口（第一次按热键时创建，收起时 `set_visible(false)` 秒关秒开）。
pub struct QuickWindow {
    pub window: Arc<Window>,
    pub surface: Surface,
    pub egui: Egui,
    pub uin: UiInput,
    pub state: QuickState,
    pub visible: bool,
    pub focused: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub next_repaint: Option<Instant>,
    pending_size: Option<[u32; 2]>,
    present_fails: u32,
    start: Instant,
    failed_drafts: std::collections::VecDeque<(String, Vec<PathBuf>, QuickDest)>,
}

fn center_on(m: &winit::monitor::MonitorHandle, pw: i32, ph: i32) -> PhysicalPosition<i32> {
    let ms = m.size();
    let mp = m.position();
    let x = mp.x + (ms.width as i32 - pw) / 2;
    let y = mp.y + ((ms.height as i32 - ph) / 3).max(40);
    PhysicalPosition::new(x, y)
}

impl QuickWindow {
    pub fn create(el: &ActiveEventLoop, theme: &Theme, folder: Option<PathBuf>) -> Self {
        let [w, h] = theme.ui_style("quick_memo", &[]).size;
        let [mw, mh] = theme.ui_style("quick_memo_min", &[]).size;
        let mut attrs = Window::default_attributes()
            .with_title("Sprout 速记")
            .with_window_icon(crate::brand::window_icon())
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(LogicalSize::new(f64::from(w), f64::from(h)))
            .with_min_inner_size(LogicalSize::new(f64::from(mw), f64::from(mh)))
            .with_visible(false);
        if let Some(m) = el.primary_monitor().or_else(|| el.available_monitors().next()) {
            let dpr = m.scale_factor();
            let pw = (f64::from(w) * dpr) as i32;
            let ph = (f64::from(h) * dpr) as i32;
            attrs = attrs.with_position(center_on(&m, pw, ph));
        }
        let window = Arc::new(el.create_window(attrs).expect("建速记小窗"));
        let surface = Surface::new_aux(window.clone(), folder);
        let egui = Egui::new(&window, theme);
        Self {
            window,
            surface,
            egui,
            uin: UiInput::default(),
            state: QuickState::default(),
            visible: false,
            focused: false,
            shift: false,
            ctrl: false,
            alt: false,
            next_repaint: None,
            pending_size: None,
            present_fails: 0,
            start: Instant::now(),
            failed_drafts: Default::default(),
        }
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// 显示并抢过键盘焦点（不碰主窗口，主窗口最小化或藏在别的软件后面都保持原样）；若拔掉副屏后落在屏幕外，自动回中到当前可用显示器。
    pub fn summon(&mut self) {
        if !self.state.has_draft() && let Some((text, files, dest)) = self.failed_drafts.pop_front() {
            self.state.text = text;
            self.state.files = files;
            self.state.dest = dest;
            self.state.recovered = true;
        }
        self.state.fresh = true;
        self.state.menu.close();
        let on_screen = self.window.outer_position().ok().is_some_and(|pos| {
            let sz = self.window.outer_size();
            let cx = pos.x + (sz.width as i32) / 2;
            let cy = pos.y + (sz.height as i32) / 2;
            self.window.available_monitors().any(|m| {
                let mp = m.position();
                let ms = m.size();
                cx >= mp.x && cx < mp.x + ms.width as i32 && cy >= mp.y && cy < mp.y + ms.height as i32
            })
        });
        if !on_screen
            && let Some(m) = self.window.current_monitor().or_else(|| self.window.primary_monitor()).or_else(|| self.window.available_monitors().next())
        {
            let sz = self.window.outer_size();
            self.window.set_outer_position(center_on(&m, sz.width as i32, sz.height as i32));
        }
        self.visible = true;
        self.window.set_visible(true);
        self.window.set_window_level(WindowLevel::AlwaysOnTop);
        self.window.focus_window();
        self.window.request_redraw();
    }

    /// 保存草稿（非空时）并隐藏速记小窗，系统自动把焦点还给刚才的前台窗口；若有同代在途 `QuickPaste`，先暂存待粘贴回报后再落库。
    fn commit_and_hide(&mut self, snap: &Snapshot, default_board: &str, out: &mut Outbox) {
        if let Some(draft) = self.state.take_save(snap, default_board) { out.send(draft); }
        self.visible = false;
        self.focused = false;
        self.next_repaint = None;
        // 隐藏后收不到松键消息。清掉这条草稿的按键、光标和撤销历史，避免带入下一条。
        (self.ctrl, self.alt, self.shift) = (false, false, false);
        self.uin = UiInput::default();
        let _ = self.egui.on_event(&self.window, &WindowEvent::Focused(false));
        TextEdit::store_state(self.egui.ctx(), EguiId::unique("quick-memo-edit"), Default::default());
        self.window.set_visible(false);
        if !self.failed_drafts.is_empty() { self.summon(); }
    }

    /// 异步 `QuickPaste` 回包：仍在同代显示中则挂进草稿，若已提交收起则补进该代待落库草稿（或丢弃防串场）。
    pub fn finish_paste(&mut self, ticket: crate::ops::Ticket, files: Option<&[PathBuf]>) -> Option<Request> {
        let count = self.state.files.len();
        let save = self.state.pasted(ticket, files.unwrap_or_default());
        if self.visible && count != self.state.files.len() { self.window.request_redraw(); }
        save
    }

    /// 正常退出先消费最后一帧键盘输入。换库时不能对恢复中的草稿反复提交。
    pub fn save_for_exit(&mut self, theme: &Theme, snap: &Snapshot, default_board: &str, out: &mut Outbox, explicit: bool) {
        if self.visible && (explicit || !self.state.recovered) {
            self.redraw(theme, snap, default_board, out, true);
        }
    }

    /// 事件循环意外结束时，尽力保留尚未提交的内容。正常退出已经收齐所有附件。
    pub fn take_deferred_saves(&mut self, snap: &Snapshot, default_board: &str) -> Vec<Request> {
        self.state.pending_pastes.clear();
        std::mem::take(&mut self.state.deferred_save).into_values()
            .chain(self.failed_drafts.drain(..).map(|(text, files, dest)| (text, files, dest.target_arg(snap, default_board))))
            .filter(|(text, files, _)| !text.trim().is_empty() || !files.is_empty())
            .map(|(text, files, target)| Request::QuickSave { text, files, target }).collect()
    }

    pub fn recover(&mut self, text: String, files: Vec<PathBuf>, target: Option<&str>, snap: &Snapshot, default_board: &str) {
        self.failed_drafts.push_back((text, files, QuickDest::restore(target, snap, default_board)));
        if !self.visible { self.summon(); }
    }

    /// 按下全局热键：没开就呼出；开着但失了焦就拉回前台聚焦；开着且正持焦就存好收起（一键开合）。
    pub fn toggle(&mut self, theme: &Theme, snap: &Snapshot, default_board: &str, out: &mut Outbox) {
        if !self.visible {
            self.summon();
        } else if !self.focused {
            self.state.fresh = true;
            self.window.focus_window();
            self.window.request_redraw();
        } else {
            self.redraw(theme, snap, default_board, out, true);
        }
    }

    pub fn on_event(&mut self, event: WindowEvent, theme: &Theme, snap: &Snapshot, default_board: &str, out: &mut Outbox) {
        if matches!(event, WindowEvent::RedrawRequested) {
            if self.visible {
                self.redraw(theme, snap, default_board, out, false);
            } else {
                self.next_repaint = None;
            }
            return;
        }
        if !self.visible {
            return;
        }
        if matches!(event, WindowEvent::Resized(s) if s.width == 0 || s.height == 0) {
            return;
        }
        // 关闭键本身不应插入换行或留到下次呼出。先消化已经排队的最后几个字。
        if matches!(event, WindowEvent::CloseRequested) {
            if self.visible { self.redraw(theme, snap, default_board, out, true); }
            return;
        }
        if let WindowEvent::KeyboardInput { event: ke, .. } = &event
            && ke.state == ElementState::Pressed
            && self.visible
        {
            let esc = ke.logical_key == Key::Named(NamedKey::Escape);
            let save = self.ctrl && !self.alt && (ke.logical_key == Key::Named(NamedKey::Enter)
                || matches!(&ke.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("s"))
                || (ke.logical_key == Key::Named(NamedKey::Process) && ke.physical_key == PhysicalKey::Code(KeyCode::KeyS)));
            if esc || save {
                if ke.repeat { return; }
                if esc && self.state.menu.close() {
                    self.state.fresh = true;
                    self.window.request_redraw();
                } else {
                    self.redraw(theme, snap, default_board, out, true);
                }
                return;
            }
        }

        // 先拦下媒体/文件粘贴（图片 / 本地文件）：交给命令线程导入，丢掉 egui 同时贴进来的文字。
        if let WindowEvent::KeyboardInput { event: ke, .. } = &event
            && ke.state == ElementState::Pressed
            && self.ctrl
            && !self.shift
            && !self.alt
            && (matches!(&ke.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v"))
                || (ke.logical_key == Key::Named(NamedKey::Process) && ke.physical_key == PhysicalKey::Code(KeyCode::KeyV)))
            && crate::paste::holds_files()
        {
            self.state.drop_paste_text = true;
            if let Some(t) = out.send(Request::QuickPaste) {
                self.state.pending_pastes.push((t, self.state.epoch));
            }
            self.window.request_redraw();
            return;
        }

        // 菜单的点按和滚轮只交给菜单，不能顺带改变正文光标或滚动正文。
        let menu_input = self.state.menu.is_open()
            && matches!(event, WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. });
        let repaint = !menu_input && self.egui.on_event(&self.window, &event).repaint;
        let typing = self.egui.ctx().egui_wants_keyboard_input();
        let dpr = self.window.scale_factor() as f32;
        self.uin.on_event(&event, dpr, typing, self.shift);

        let mut redraw = false;
        match event {
            WindowEvent::Focused(f) => {
                self.focused = f;
                if !f {
                    self.shift = false;
                    self.ctrl = false;
                    self.alt = false;
                    self.uin.blur();
                }
                redraw = true;
            }
            WindowEvent::Resized(s) => {
                self.pending_size = Some([s.width, s.height]);
                redraw = true;
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.ctrl = if cfg!(target_os = "macos") { m.state().super_key() } else { m.state().control_key() };
                self.alt = m.state().alt_key();
                redraw = true;
            }
            WindowEvent::HoveredFile(p) => {
                self.state.menu.close();
                self.state.hover_files.push(p);
                redraw = true;
            }
            WindowEvent::HoveredFileCancelled => {
                self.state.hover_files.clear();
                redraw = true;
            }
            WindowEvent::DroppedFile(p) => {
                self.state.hover_files.clear();
                self.state.add_files([p]);
                redraw = true;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                redraw = true;
            }
            _ => {}
        }

        if self.visible && (redraw || menu_input || repaint) {
            self.window.request_redraw();
        }
    }

    fn redraw(&mut self, theme: &Theme, snap: &Snapshot, default_board: &str, out: &mut Outbox, closing: bool) {
        if let Some([w, h]) = self.pending_size.take() {
            self.surface.resize(w, h);
        }
        let [w, h] = self.surface.size();
        let win = [w as f32, h as f32];
        let dpr = self.window.scale_factor() as f32;
        let now = self.start.elapsed().as_secs_f64();
        let input = self.uin.take();
        let reduced = crate::os_motion::reduced();

        let qf = self.state.frame(theme, snap, &input, win, dpr, now, reduced);
        if qf.drag_window {
            let _ = self.window.drag_window();
        }
        if qf.open_picker {
            self.state.picker.open_for(self.window.clone());
        }

        let keep_rect = {
            let r = qf.text_rect.map(|v| v / dpr);
            egui::Rect::from_min_max(egui::pos2(r[0], r[1]), egui::pos2(r[2], r[3]))
        };
        let commit = closing || qf.commit_and_hide;
        let (mut egui_frame, delay) = self.egui.run(&self.window, (qf.out.cursor, qf.out.cursor_held), Some(keep_rect), |ctx| {
            self.state.show_editor(ctx, qf.text_rect, theme, dpr);
        });

        qf.clip_editor(&mut egui_frame);
        let presented = self.surface.present(&qf.out.list, egui_frame);
        let retry = if presented {
            self.present_fails = 0;
            None
        } else {
            let wait = std::time::Duration::from_millis(16 << self.present_fails.min(6));
            self.present_fails += 1;
            Some(wait)
        };

        if commit {
            self.commit_and_hide(snap, default_board, out);
            return;
        }

        if qf.out.animating {
            self.window.request_redraw();
            self.next_repaint = None;
        } else {
            let blink = self.focused.then_some(delay).flatten();
            self.next_repaint = [retry, blink].into_iter().flatten().min().map(|d| Instant::now() + d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_name_preserves_extension_and_chinese_characters() {
        let fits = |s: &str| s.chars().count() <= 9;
        assert_eq!(attachment_label("一二三四五六七八九.png", fits), "一二三四….png");
        assert_eq!(attachment_label("第二章.pdf", fits), "第二章.pdf");
        assert_eq!(attachment_label("第三章插图 18.png", fits), "第三…18.png");
        assert_eq!(attachment_label("📎文件附件附件附件附件", fits), "📎文件附件附件附…");
    }

    #[test]
    fn quick_state_blank_creates_nothing_and_attachment_only_saves() {
        let snap = Snapshot::default();
        let mut st = QuickState::default();
        st.text = "  \n  ".into();
        assert!(st.take_save(&snap, "main").is_none());

        st.files.push(PathBuf::from("shot.png"));
        let Some(Request::QuickSave { text, files, target }) = st.take_save(&snap, "main") else {
            panic!("有附件应能保存");
        };
        assert!(text.is_empty());
        assert_eq!(files.len(), 1);
        assert_eq!(target, None);

        st.text = "速记想法\n第二行正文".into();
        st.dest = QuickDest::Main;
        let Some(Request::QuickSave { text, target, .. }) = st.take_save(&snap, "main") else {
            panic!("有文字应能保存");
        };
        assert!(text.starts_with("速记想法"));
        assert_eq!(target.as_deref(), Some("main"));
    }

    #[test]
    fn retry_uses_the_failed_notes_own_destination() {
        let mut snap = Snapshot::default();
        let main = QuickDest::restore(Some("main"), &snap, "main");
        assert_eq!(main, QuickDest::Main);
        assert_eq!(QuickDest::restore(None, &snap, "main"), QuickDest::Inbox);
        let id = Id(101);
        snap.nodes.insert(Id(1), kb_domain::Node { id: Id(1), kind: board::KIND.into(), status: kb_domain::Status::Confirmed, title: "随笔".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(kb_domain::Instance { id, node: Id(1), region: Id(2), parent: None, pos: [0.0; 2], size: None, z: None, pad: None, style: None });
        let target = Some(id.to_string());
        let dest = QuickDest::restore(target.as_deref(), &snap, "main");
        assert_eq!(dest.target_arg(&snap, "main"), target);
        snap.instances.clear();
        assert_eq!(dest.target_arg(&snap, "main"), None);
        assert_eq!(QuickDest::restore(target.as_deref(), &snap, "main"), QuickDest::Inbox);
    }

    #[test]
    fn closing_with_pending_pastes_keeps_files_and_destination_on_the_original_note() {
        let mut s = QuickState::default();
        let snap = Snapshot::default();
        s.dest = QuickDest::Main;
        s.pending_pastes.extend([(2, s.epoch), (3, s.epoch)]);
        assert!(s.take_save(&snap, "main").is_none());
        s.text = "下一条".into();
        s.dest = QuickDest::Inbox;
        s.pending_pastes.push((4, s.epoch));
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        assert!(s.pasted(3, std::slice::from_ref(&a)).is_none());
        assert!(s.pasted(4, std::slice::from_ref(&b)).is_none());
        assert!(s.pasted(3, std::slice::from_ref(&a)).is_none());
        let Some(Request::QuickSave { text, files, target }) = s.pasted(2, std::slice::from_ref(&a)) else { panic!("已关闭的附件草稿应当保存"); };
        assert!(text.is_empty());
        assert_eq!(target.as_deref(), Some("main"));
        assert_eq!(files, vec![a]);
        let Some(Request::QuickSave { text, files, target }) = s.take_save(&snap, "main") else { panic!("应能保存下一条"); };
        assert_eq!(text, "下一条");
        assert_eq!(target, None);
        assert_eq!(files, vec![b]);
        assert!(s.deferred_save.is_empty());
        assert!(s.pending_pastes.is_empty());
    }

    #[test]
    fn attachment_shelf_scrolls_and_removes_only_the_file_under_the_pointer() {
        let theme = kb_theme::load(&[]).unwrap();
        let snap = Snapshot::default();
        let size = theme.ui_style("quick_memo_min", &[]).size;
        let memo = theme.ui_style("quick_memo", &[]);
        let chip = theme.ui_style("quick_memo_chip", &[]);
        let close = theme.ui_style("chat_chip_x", &[]);
        let mut s = QuickState::default();
        let files = (1..=6).map(|i| PathBuf::from(format!("第{i}个特别长的文档名字.pdf"))).collect::<Vec<_>>();
        s.add_files(files.clone());
        let pointer = Some([size[0] - memo.padding - chip.padding - close.size[0] / 2.0, size[1] - memo.lift - memo.gap - chip.size[1] / 2.0]);
        for (i, input) in [
            Input::default(),
            Input { pointer, wheel: 500.0, ..Input::default() },
            Input { pointer, pressed: true, down: true, ..Input::default() },
            Input { pointer, released: true, ..Input::default() },
        ].into_iter().enumerate() {
            let q = s.frame(&theme, &snap, &input, size, 1.0, i as f64, true);
            assert!(q.text_rect[3] - q.text_rect[1] >= 2.0 * memo.title.line(1.0));
        }
        assert_eq!(s.files, files[..5]);
    }

    #[test]
    fn long_destination_menu_stays_on_screen_and_scrolls_in_one_column() {
        use kb_domain::{Node, Region, node::Status};
        let mut snap = Snapshot::default();
        let main_reg = Id(1);
        snap.regions.insert(main_reg, Region { id: main_reg, name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        for i in 10..25u128 {
            snap.nodes.insert(Id(i), Node { id: Id(i), kind: board::KIND.into(), status: Status::Confirmed, title: format!("板{i}"), body: String::new(), aliases: Vec::new() });
            snap.instances.push(kb_domain::Instance { id: Id(100 + i), node: Id(i), region: main_reg, parent: None, pos: [0.0; 2], size: Some([400.0, 300.0]), z: Some(0.0), pad: None, style: None });
        }
        let mut st = QuickState::default();
        let theme = kb_theme::load(&[]).unwrap();
        let size = theme.ui_style("quick_memo_min", &[]).size;
        st.open_dest_menu(&snap, [16.0, 180.0, 120.0, 214.0], 1.0);
        let _ = st.frame(&theme, &snap, &Input::default(), size, 1.0, 0.0, true);
        let panel = st.menu.rect().unwrap();
        assert!(panel[0] >= 0.0 && panel[2] <= size[0] && panel[1] >= 0.0 && panel[3] <= size[1]);
        assert!(st.menu.row_rect(1, 0).is_none());
        let first = st.menu.row_rect(0, 0).unwrap();
        let input = Input { wheel: 200.0, pointer: Some([(panel[0] + panel[2]) / 2.0, (panel[1] + panel[3]) / 2.0]), ..Input::default() };
        let _ = st.frame(&theme, &snap, &input, size, 1.0, 1.0, true);
        assert!(st.menu.row_rect(0, 0).unwrap()[1] < first[1]);
    }
}
