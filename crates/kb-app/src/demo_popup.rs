//! 独立的可缩放白板弹窗（对话「演示白板」与阅读「本书专属白板」共用）：
//! - 收集盒里的演示白板、或尚未放到主白板上的书籍专属白板在此弹出，不污染主白板；
//! - 弹窗自带独立 `Stage`（白板 + 相机 + 视口），支持拖拽平移、滚轮缩放；
//! - 弹窗右下角支持自由拖拽缩放弹窗尺寸；
//! - 弹窗左上角的钮打开选白板的弹层（board_picker.rs，居中的树加大预览）：
//!   选到主白板或主白板上的子白板时自动关闭弹窗、直接在主白板打开。

use std::sync::Arc;

use kb_ai::Target;
use kb_domain::{Id, Snapshot, demo};
use kb_scene::{
    sheet,
    Board, Viewport,
    draw::{Prim, Rect},
    measure,
    space::Config as SpaceConfig,
    ui::Ui as BoardUi,
};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Input, Ui, geom::contains, id::Id as UiId};

use crate::{
    board_picker::{BoardPicker, Choice, Mode},
    chat::target,
    layers::COVER,
    stage::Stage,
};

fn id(part: &str) -> UiId {
    UiId::new("demo_popup").part(part)
}

/// 弹窗里这一帧需要主界面执行的结果。
pub enum Action {
    /// 用户在左上角「切换工作白板」下拉浮窗里选了新白板。
    Switch { mode: Mode, choice: Choice },
}

pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub area: Rect,
    pub win: [f32; 2],
    pub input: &'a Input,
    pub dpr: f32,
    pub now: f64,
    pub reduced: bool,
    pub target: Target,
    pub space_cfg: SpaceConfig,
}

pub struct DemoPopup {
    open: bool,
    mode: Mode,
    /// 当前弹窗要展示的白板（演示板枢纽卡/框实例 id，或书籍专属白板区域 id；None = 尚无内容，显示空画布）。
    board_id: Option<Id>,
    /// 书本模式下的书名与当前选中的切换项。
    book_title: Option<String>,
    read_choice: Choice,
    stage: Option<Stage>,
    opened_key: Option<Id>,
    picker: BoardPicker,
    /// 用户拖拽调整后的弹窗尺寸（逻辑像素；None = 默认尺寸）。
    custom_size: Option<[f32; 2]>,
    /// 正在拖右下角缩放弹窗：(按下时指针，按下时逻辑尺寸)。
    resizing: Option<([f32; 2], [f32; 2])>,
    /// 画布拖拽平移中的上一帧指针位置（物理像素）。
    panning: Option<[f64; 2]>,
    panel_rect: Rect,
    canvas_rect: Rect,
    switch_rect: Rect,
    grip_rect: Rect,
}

impl Default for DemoPopup {
    fn default() -> Self {
        Self {
            open: false,
            mode: Mode::Demo,
            board_id: None,
            book_title: None,
            read_choice: Choice::Book,
            stage: None,
            opened_key: None,
            picker: BoardPicker::new("popup_board_picker"),
            custom_size: None,
            resizing: None,
            panning: None,
            panel_rect: [0.0; 4],
            canvas_rect: [0.0; 4],
            switch_rect: [0.0; 4],
            grip_rect: [0.0; 4],
        }
    }
}

impl DemoPopup {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// 打开独立演示白板弹窗（对话用）。
    pub fn open(&mut self, board: Option<Id>) {
        self.open = true;
        self.mode = Mode::Demo;
        self.book_title = None;
        if self.board_id != board {
            self.board_id = board;
            self.opened_key = None;
        }
        self.picker.close();
        self.panning = None;
        self.resizing = None;
    }

    /// 打开独立书籍专属白板弹窗（阅读页用，支持自由缩放尺寸）。
    pub fn open_book_board(&mut self, book_title: String, region: Option<Id>) {
        self.open = true;
        self.mode = Mode::Read;
        self.book_title = Some(book_title);
        self.read_choice = Choice::Book;
        if self.board_id != region {
            self.board_id = region;
            self.opened_key = None;
        }
        self.picker.close();
        self.panning = None;
        self.resizing = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.picker.close();
        self.panning = None;
        self.resizing = None;
    }

    /// Esc：先收起左上角切换浮窗，再关闭弹窗。
    pub fn esc(&mut self) -> bool {
        if !self.open {
            return false;
        }
        if self.picker.is_open() {
            self.picker.close();
        } else {
            self.close();
        }
        true
    }

    pub fn picker_open(&self) -> bool {
        self.picker.is_open()
    }

    /// 滚轮缩放弹窗内的独立白板。
    pub fn wheel(&mut self, pointer: [f64; 2], delta_y: f64, theme: &Theme) -> bool {
        if !self.open {
            return false;
        }
        let pf = [pointer[0] as f32, pointer[1] as f32];
        if !contains(self.panel_rect, pf) {
            return false;
        }
        if self.picker.is_open() || !contains(self.canvas_rect, pf) {
            return true;
        }
        if let Some(stage) = self.stage.as_mut() {
            let local = [pointer[0] - self.canvas_rect[0] as f64, pointer[1] - self.canvas_rect[1] as f64];
            let k = (delta_y * theme.view.wheel).exp();
            let next = (stage.view.zoom * k).clamp(theme.view.zoom_min, theme.view.zoom_max);
            let at = stage.view.to_world(local);
            stage.view.zoom = next;
            let after = stage.view.to_world(local);
            stage.view.pan[0] += at[0] - after[0];
            stage.view.pan[1] += at[1] - after[1];
        }
        true
    }

    /// 绘制弹窗与内部独立白板，返回是否仍在动画中。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        if !self.open {
            return false;
        }
        let d = f.dpr;
        let pad = f.theme.ui_style("page_paper", &[]).padding.max(f.theme.ui.focus.pad[0]) * d;
        let head_h = ui.size("button")[1] + pad;
        let full = [0.0, 0.0, f.win[0], f.win[1]];

        // 弹窗尺寸：默认占可用区域的 84%，支持拖右下角把手自由缩放（360×280 到可用区域上限）。
        let max_w = ((f.area[2] - f.area[0]) - pad * 2.0).max(360.0 * d);
        let max_h = ((f.area[3] - f.area[1]) - pad * 2.0).max(280.0 * d);
        let def_w = if self.mode == Mode::Read { (f.win[0] * (1.0 - f.theme.ui.read.split) - pad * 1.5).clamp(380.0 * d, max_w) } else { max_w * 0.84 };
        let def_h = if self.mode == Mode::Read { (f.win[1] - pad * 2.0).min(max_h) } else { max_h * 0.84 };

        // 处理右下角拖拽缩放
        if !f.input.down {
            self.resizing = None;
        } else if let Some((start_p, start_sz)) = self.resizing
            && let Some(p) = f.input.pointer
        {
            let nw = (start_sz[0] + (p[0] - start_p[0]) / d).clamp(360.0, max_w / d);
            let nh = (start_sz[1] + (p[1] - start_p[1]) / d).clamp(280.0, max_h / d);
            self.custom_size = Some([nw, nh]);
        } else if f.input.pressed
            && !self.picker.is_open()
            && let Some(p) = f.input.pointer
            && contains(self.grip_rect, p)
        {
            let cur = self.custom_size.unwrap_or([def_w / d, def_h / d]);
            self.resizing = Some((p, cur));
        }

        let (w, h) = match self.custom_size {
            Some([cw, ch]) => ((cw * d).clamp(360.0 * d, max_w), (ch * d).clamp(280.0 * d, max_h)),
            None => (def_w, def_h),
        };
        let (x0, y0) = if self.mode == Mode::Read {
            // 阅读模式靠右贴边弹出，左边书页保持清晰可见。
            ((f.win[0] - w - pad * 0.75).max(f.area[0] + pad * 0.5), (f.win[1] - h) / 2.0)
        } else {
            (f.area[0] + (f.area[2] - f.area[0] - w) / 2.0, f.area[1] + (f.area[3] - f.area[1] - h) / 2.0)
        };
        let panel: Rect = [x0, y0, x0 + w, y0 + h];
        let canvas: Rect = [x0, y0 + head_h, x0 + w, y0 + h];
        let grip = 22.0 * d;
        self.panel_rect = panel;
        self.canvas_rect = canvas;
        self.grip_rect = [panel[2] - grip, panel[3] - grip, panel[2], panel[3]];

        // 解析展示目标：框实例（演示板）或区域（书本专属白板）。
        let frame_id = self
            .board_id
            .and_then(|id| demo::frame(f.snap, id).or_else(|| f.snap.instance(id).map(|i| i.id)));
        let book_region = if frame_id.is_none() && self.mode == Mode::Read {
            self.board_id
                .filter(|id| f.snap.regions.contains_key(id))
                .or_else(|| self.book_title.as_deref().and_then(|t| f.snap.region_named(t)).map(|r| r.id))
        } else {
            None
        };
        let show_key = frame_id.or(book_region);

        // 初始化或同步独立 Stage。
        let cw = (canvas[2] - canvas[0]).max(1.0) as f64;
        let ch = (canvas[3] - canvas[1]).max(1.0) as f64;
        let stage = self.stage.get_or_insert_with(|| {
            Stage::new(Board::new(f.space_cfg), Viewport { pan: [0.0, 0.0], zoom: 1.0, size: [cw, ch], dpr: d as f64 })
        });
        stage.view.size = [cw, ch];
        stage.view.dpr = d as f64;
        stage.take_built();

        // 若切到了新的白板，用相机对准它。
        if show_key != self.opened_key {
            if let Some(fid) = frame_id {
                if let Some(c) = stage.board.drawn() {
                    stage.camera.open(fid, f64::from(f.theme.ai_demo.fill), [0.0, 0.0, cw, ch], &mut stage.view, c, f.now, f.theme);
                    self.opened_key = Some(fid);
                }
            } else if let Some(rid) = book_region {
                if let Some(c) = stage.board.drawn() {
                    let pts: Vec<[f64; 2]> = f.snap.instances.iter().filter(|i| i.region == rid && i.parent.is_none()).map(|i| i.pos).collect();
                    if !pts.is_empty() {
                        let cx = pts.iter().map(|p| p[0]).sum::<f64>() / pts.len() as f64;
                        let cy = pts.iter().map(|p| p[1]).sum::<f64>() / pts.len() as f64;
                        stage.view.pan = [cx, cy];
                    }
                    let _ = c;
                    self.opened_key = Some(rid);
                }
            } else {
                self.opened_key = None;
            }
        }

        // 画布拖拽平移（未在缩放、未开菜单时）。
        if !f.input.down || self.resizing.is_some() {
            self.panning = None;
        } else if !self.picker.is_open()
            && let Some(p) = f.input.pointer
            && contains(canvas, p)
            && !contains(self.grip_rect, p)
        {
            let p64 = [p[0] as f64, p[1] as f64];
            if let Some(prev) = self.panning {
                let scale = stage.view.zoom * stage.view.dpr;
                if scale > 0.0 {
                    stage.view.pan[0] -= (p64[0] - prev[0]) / scale;
                    stage.view.pan[1] -= (p64[1] - prev[1]) / scale;
                }
            }
            self.panning = Some(p64);
        }

        // 点在蒙层空白处关闭弹窗（仅对话演示弹窗用蒙层；阅读模式点左半边书页不关弹窗、让用户一边读书一边看白板！）。
        if self.mode == Mode::Demo
            && f.input.pressed
            && !self.picker.is_open()
            && let Some(p) = f.input.pointer
            && !contains(panel, p)
        {
            self.close();
            return false;
        }

        stage.begin(f.now, f.reduced);
        let board_ui = BoardUi {
            cursor: f.input.pointer.filter(|&p| contains(canvas, p) && !self.picker.is_open()).map(|p| [p[0] - canvas[0], p[1] - canvas[1]]),
            ..Default::default()
        };
        let frame = if show_key.is_some() {
            Some(stage.draw(f.snap, f.theme, &board_ui, f.now))
        } else {
            None
        };
        let need_open = show_key.is_some() && show_key != self.opened_key;
        let animating = need_open || frame.as_ref().is_some_and(|fr| fr.animating) || stage.camera.flying();

        let (btn_text, current_choice) = match self.mode {
            Mode::Demo => {
                let (label, _) = target::label(f.target, f.snap);
                let ch = match f.target {
                    Target::NewDemo => Choice::NewDemo,
                    Target::Main => Choice::Main,
                    Target::Board(id) => Choice::Board { id, name: label.clone() },
                    Target::Session => Choice::NewDemo,
                };
                (label, ch)
            }
            Mode::Read => {
                let label = match &self.read_choice {
                    Choice::Book => "本书专属白板",
                    Choice::Main => "主白板",
                    Choice::Board { name, .. } => name.as_str(),
                    Choice::NewDemo => "新演示白板",
                };
                (label.to_string(), self.read_choice.clone())
            }
            Mode::Move => unreachable!("这个弹窗只开演示、阅读两种"),
        };
        let btn_style = f.theme.ui_style("button", &[]);
        let btn_h = ui.size("button")[1];
        let btn_w = (measure::width(&btn_text, btn_style.title.size, btn_style.title.tracking) * d + ui.size("icon")[0] + pad * 2.5).min(w * 0.72);
        let switch_r: Rect = [x0 + pad / 2.0, y0 + (head_h - btn_h) / 2.0, x0 + pad / 2.0 + btn_w, y0 + (head_h + btn_h) / 2.0];
        let close_sz = ui.size("enter_btn");
        let close_r: Rect = [x0 + w - pad / 2.0 - close_sz[0], y0 + (head_h - close_sz[1]) / 2.0, x0 + w - pad / 2.0, y0 + (head_h + close_sz[1]) / 2.0];
        self.switch_rect = switch_r;

        let veil = f.theme.ui.focus.veil.0;
        let paper = f.theme.ui_style("page_paper", &[]);
        let round = sheet::radius(&paper, d, panel);
        let shape = sheet::corner(paper.corner, round, panel, f.theme.lod.corner * d);
        let sep_c = f.theme.ui_style("page_paper", &[]).stroke.color.0;
        let desk = f.theme.global.background.0;
        let has_board = show_key.is_some();
        let mode = self.mode;
        let book_title = self.book_title.as_deref();
        let grip_r = self.grip_rect;
        let grip_c = f.theme.ui_style("scroll", &[]).fill.0;

        let (sizing, panning) = (self.resizing.is_some(), self.panning.is_some());
        ui.layer(COVER, |ui| {
            if sizing {
                ui.cursor_hold(Cursor::ResizeNwSe);
            } else if panning {
                ui.cursor_hold(Cursor::Grabbing);
            }
            ui.cursor_over(grip_r, Cursor::ResizeNwSe);
            if mode == Mode::Demo {
                ui.prims([Prim::Fill { rect: full, radius: 0.0, corner: 1.0, color: veil }]);
            }
            ui.surface(id("panel"), panel, "page_paper");

            // 白板画布贴着纸的下沿：按纸的圆角裁，下面两角才和纸对得上。
            ui.prims([Prim::Clip { rect: panel, radius: round, corner: shape }, Prim::Fill { rect: canvas, radius: 0.0, corner: 1.0, color: desk }]);
            if let Some(fr) = frame {
                let mut prims = Vec::with_capacity(fr.list.items.len() + 2);
                // 裁剪框按变换前的坐标算（画面原点在画布左上角）。
                let local = [0.0, 0.0, canvas[2] - canvas[0], canvas[3] - canvas[1]];
                prims.push(Prim::Layer { clip: local, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, canvas[0], canvas[1]] });
                prims.extend(fr.list.items);
                prims.push(Prim::Unlayer);
                ui.prims(prims);
            } else if !has_board {
                let hint_h = btn_h;
                let cy = (canvas[1] + canvas[3]) / 2.0;
                let msg = if mode == Mode::Read {
                    "选中书页文字或框选截图点「摘」，卡片会自动放进本书专属白板"
                } else {
                    "在对话中让 AI 整理或演示，内容会自动摆进这块独立演示白板"
                };
                ui.label([canvas[0], cy - hint_h / 2.0, canvas[2], cy + hint_h / 2.0], msg, "input_hint");
            }
            ui.prims([Prim::Unclip]);

            // 顶栏分隔线 + 左上角「切换工作白板」按钮 + 右上角关闭按钮。
            ui.prims([Prim::Fill { rect: [x0, canvas[1] - d, x0 + w, canvas[1]], radius: 0.0, corner: 1.0, color: sep_c }]);
            ui.drop_button(id("switch"), switch_r, &btn_text, self.picker.is_open());
            ui.icon_button_as(id("close"), close_r, Icon::Close, "enter_btn", Flags::default());

            // 右下角缩放斜线抓手提示（可拖拽调整弹窗大小）
            let gx = grip_r[2] - 5.0 * d;
            let gy = grip_r[3] - 5.0 * d;
            ui.prims([
                Prim::Line { points: vec![[gx - 9.0 * d, gy], [gx, gy - 9.0 * d]], color: grip_c, width: 1.5 * d },
                Prim::Line { points: vec![[gx - 4.0 * d, gy], [gx, gy - 4.0 * d]], color: grip_c, width: 1.5 * d },
            ]);

            ui.claim(if mode == Mode::Demo { full } else { panel });
        });
        // 选白板的弹层居中盖整窗，摆在弹窗之上。
        self.picker.frame(ui, f.theme, d, f.win, f.input.pointer, f.snap, f.space_cfg, mode, &current_choice, book_title);

        animating || self.picker.busy()
    }

    /// 处理弹窗顶栏按钮与左上角切换浮窗事件。
    pub fn handle(&mut self, events: &[Event]) -> Option<Action> {
        if !self.open {
            return None;
        }
        if let Some(choice) = self.picker.handle(events) {
            return Some(Action::Switch { mode: self.mode, choice });
        }
        for e in events {
            if matches!(e, Event::Clicked(i) if *i == id("close")) {
                self.close();
                return None;
            }
            if matches!(e, Event::Clicked(i) if *i == id("switch")) {
                self.picker.toggle();
                return None;
            }
        }
        None
    }

    /// egui 那一趟：左上角白板搜索框打开时接收打字。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        if self.open {
            self.picker.field(ctx, theme, dpr);
        }
    }
}

/// 判断某个目标白板是否属于收集盒里的独立演示板（true = 弹独立白板窗；false = 主白板上的白板，直接跳转不弹窗）。
pub fn is_standalone(snap: &Snapshot, target: Target) -> bool {
    match target {
        Target::Session | Target::NewDemo => true,
        Target::Main => false,
        Target::Board(id) => is_demo_board(snap, id),
    }
}

/// 判断某个具体 board id 是否是独立演示板。
pub fn is_demo_board(snap: &Snapshot, id: Id) -> bool {
    demo::frame(snap, id).is_some()
        || snap.instance(id).and_then(|i| snap.nodes.get(&i.node)).is_some_and(demo::is_demo)
}

/// 找不到指定 id 时，返回快照里最近一块演示板（若有）。
pub fn latest_demo(snap: &Snapshot) -> Option<Id> {
    snap.nodes.values().filter(|n| demo::is_demo(n) && demo::frame(snap, n.id).is_some()).map(|n| n.id).max()
}
