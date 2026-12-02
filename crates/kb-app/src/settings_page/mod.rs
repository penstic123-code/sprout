//! 设置页（restyle-v3.md S5，ui-redesign.md「设置规矩」，editor.md「设置页」）：导航右上的设置进来，盖住白板露出来的那块（同闪卡页，聊天面板留着）。
//! 小节：字体、外观、AI、导出（画笔和墨色不在这里，在白板工具条的画笔小纸里，ink_pop.rs）。控件只四种：样张块、分段、拨钮、"名字 …… 值"（每日整理是拨钮，开了才出整理时间；模型显示快 / 均衡 / 强）。改了立即生效，没有保存钮：
//! 每一下都发给命令线程（ops.rs `SetLook` / `SetModel` / `SetOrganize` / `SetKey`），由它写知识库的 settings.toml，写完回新的一份；
//! 字体、桌面由外壳换主题层（window.rs → themes.rs）。这里先按点的那一下显示（`look` 是本地一份），回来的那份再盖上。
//! 备份与同步一节等 B 系列有了再出，现在不画（不放假数据）；导出一节在 export.rs（状态、画、点击都在那里）。
//! 摆放在 place.rs（唯一的函数），画在 view.rs。

mod export;
mod library;
mod place;
mod view;

use kb_scene::draw::{Color, Rect};
use kb_ui::{Event, Ui};
use toml::Value;

use crate::{ai, background::Keyed, ops::Request, overlays::{Effect, Overlay, PageIn}, settings::Look};

pub use export::Export;

/// 设置页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("settings").part(name)
}

/// 页上的几样控件（小节表里认是哪一个，事件按它的名字回来）。
#[derive(Clone, Copy, PartialEq)]
enum Ctl {
    FontTitle,
    FontBody,
    Size,
    Desk,
    /// 一条 AI 连接（`CONNS` 里第几条）。
    Conn(usize),
    Chat,
    RoutineModel,
    Routine,
    Organize,
    Key,
    ExportWhat,
    ExportDir,
    ExportRun,
    /// 知识库一节的固定行（library.rs）和最近的第几个库。
    Lib(library::Row),
    LibRecent(usize),
}

impl Ctl {
    fn name(self) -> &'static str {
        match self {
            Ctl::FontTitle => "font_title",
            Ctl::FontBody => "font_body",
            Ctl::Size => "size",
            Ctl::Desk => "desk",
            Ctl::Chat => "chat",
            Ctl::Conn(_) => "conn",
            Ctl::RoutineModel => "routine_model",
            Ctl::Routine => "routine",
            Ctl::Organize => "organize",
            Ctl::Key => "key",
            Ctl::ExportWhat => "export_what",
            Ctl::ExportDir => "export_dir",
            Ctl::ExportRun => "export_run",
            Ctl::Lib(r) => r.name(),
            Ctl::LibRecent(_) => "lib_recent",
        }
    }
}

/// 小节里的一块：小字、一排样张块（几块）、一行"名字 …… 值"。
enum Block {
    Sub(&'static str),
    Tiles(Ctl, usize),
    Row(&'static str, Ctl),
}

struct Section {
    name: &'static str,
    blocks: Vec<Block>,
}

/// AI 的三条连接：行名和它的值，顺序同 `ChatBackend::ALL`（聊天和整理共用这一个选择，design/chat-ai.md「连接」）。
const CONNS: [(&str, kb_ai::ChatBackend); 3] = [("Claude 密钥", kb_ai::ChatBackend::Api), ("本机 Claude Code", kb_ai::ChatBackend::ClaudeCode), ("本机 Codex", kb_ai::ChatBackend::Codex)];

/// 小节表：摆放和画都按它走，加一项只改这里。
fn sections(look: &Look, ai: &ai::AiInfo, recent: usize) -> Vec<Section> {
    let fonts = look.fonts.choices.len();
    vec![
        Section { name: "字体", blocks: vec![Block::Sub("标题"), Block::Tiles(Ctl::FontTitle, fonts), Block::Sub("正文"), Block::Tiles(Ctl::FontBody, fonts), Block::Row("字号", Ctl::Size)] },
        Section { name: "外观", blocks: vec![Block::Tiles(Ctl::Desk, look.styles.len())] },
        Section { name: "AI", blocks: ai_blocks(ai) },
        Section { name: "知识库", blocks: library_blocks(recent) },
        Section { name: "导出", blocks: vec![Block::Row("内容", Ctl::ExportWhat), Block::Row("位置", Ctl::ExportDir), Block::Row("", Ctl::ExportRun)] },
    ]
}

/// 知识库一节：当前、新建、打开、教程，再是最近的库（每个一行，行名在 library.rs 里画库名）。
fn library_blocks(recent: usize) -> Vec<Block> {
    use library::Row::*;
    [Block::Row("当前", Ctl::Lib(Current)), Block::Row("我自己的库", Ctl::Lib(New)), Block::Row("其他位置", Ctl::Lib(Open)), Block::Row("移动当前库", Ctl::Lib(Move)), Block::Row("教程库", Ctl::Lib(Tutorial)), Block::Row("备份", Ctl::Lib(Backup)), Block::Row("从备份恢复", Ctl::Lib(Restore))]
        .into_iter()
        .chain((0..recent).map(|k| Block::Row("", Ctl::LibRecent(k))))
        .collect()
}

/// AI 一节：连接三行（小字"连接"下面），模型，每日整理（开关，开了才出时间），密钥。
fn ai_blocks(ai: &ai::AiInfo) -> Vec<Block> {
    let conns = CONNS.iter().enumerate().map(|(k, (name, _))| Block::Row(name, Ctl::Conn(k)));
    let organize = (!ai.organize.is_empty()).then_some(Block::Row("整理时间", Ctl::Organize));
    [Block::Sub("连接")].into_iter().chain(conns).chain([Block::Row("聊天", Ctl::Chat), Block::Row("整理用", Ctl::RoutineModel), Block::Row("每日整理", Ctl::Routine)]).chain(organize).chain([Block::Row("密钥", Ctl::Key)]).collect()
}

#[derive(Default)]
pub struct SettingsPage {
    /// 开着（导航点了"设置"）。
    pub open: bool,
    /// 设置页写的几项，此刻显示的那一份：点了先改这里，命令线程写完回来的再盖上（`set_look`）。没收到之前是 None，页上不画。
    pub look: Option<Look>,
    /// 截图要翻到的位置（物理像素），下一帧交给 ui.scroll。
    scroll_to: Option<f32>,
    /// 点了返回钮，这一帧交给外壳回上一页。
    back_asked: bool,
    measure: crate::measure::Measure,
    /// 三张小桌面各自的颜色（桌面、卡、便签），按 styles/ 各合一份主题读出来。
    /// 合三份主题要几十毫秒，不能卡界面线程：第一次画页时交给后台（`work`），好了存进 `desks`。
    /// 只读内置默认 + styles/ 那几份，和用户的主题文件、主题版本无关，所以只算一次。
    desks: Option<Vec<[Color; 3]>>,
    work: Keyed<(), Vec<[Color; 3]>>,
    /// 密钥：在换（输入框开着）、刚打开待聚焦、打的字、框在哪（egui 打在上面）。
    pub key_open: bool,
    key_fresh: bool,
    key_draft: String,
    key_rect: Option<Rect>,
    requests: Vec<Request>,
    /// 导出一节的状态（export.rs）；进度由外壳按后台推来的回复写 `export.phase`。
    pub export: Export,
    /// 知识库一节的状态（library.rs）。
    library: library::Library,
}

impl SettingsPage {
    pub fn show(&mut self) {
        self.open = true;
    }

    /// 命令线程写完设置回来的那一份（启动时 `Reply::Opened` 也带一份）。
    pub fn set_look(&mut self, look: &Look) {
        self.look = Some(look.clone());
    }

    /// 截图用：小桌面颜色现算好（离屏截图只有两帧，等不了后台线程）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn desks_now(&mut self) {
        let names: Vec<String> = self.look.iter().flat_map(|l| l.styles.iter().map(|[name, _]| name.clone())).collect();
        self.desks = Some(desk_colors(&names));
    }

    /// 截图用：翻到哪。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn scroll_to(&mut self, y: f32) {
        self.scroll_to = Some(y);
    }

}

impl Overlay for SettingsPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.library.forget();
        self.key_open = false;
        self.key_fresh = false;
        self.key_draft.clear();
    }

    fn blur(&mut self) {
        self.key_open = false;
        self.key_fresh = false;
        self.key_draft.clear();
    }

    fn back(&mut self) -> bool {
        if !self.key_open {
            return false;
        }
        self.key_open = false;
        self.key_fresh = false;
        self.key_draft.clear();
        true
    }

    /// 画一帧（滚动是 `ui.scroll`：跟着滚轮一帧到位，没有动画）。
    fn frame(&mut self, ui: &mut Ui, p: &PageIn) -> bool {
        ui.surface(id("page"), p.area, "settings");
        ui.claim(p.area);
        let Some(look) = &self.look else { return false };
        self.library.refresh(p.root);
        let secs = sections(look, p.ai, self.library.recent());
        let laid = place::places(p.theme, p.area, p.dpr, &secs);
        let (scroll, height) = (id("scroll"), laid.height);
        if let Some(y) = self.scroll_to.take() {
            ui.set_scroll(scroll, y);
        }
        ui.scroll(scroll, p.area, height, |ui, top| {
            let places = laid.scrolled(top);
            if self.desks.is_none() && !self.work.busy() {
                let names: Vec<String> = look.styles.iter().map(|[name, _]| name.clone()).collect();
                self.work.submit((), move || desk_colors(&names));
            }
            if let Some(done) = self.work.take(&()) {
                self.desks = Some(done);
            }
            let desks = self.desks.as_deref().unwrap_or(&[]);
            self.key_rect = view::draw(ui, p, look, &secs, &places, desks, self.key_open, &self.export, &self.library, &mut self.measure);
        });
        self.work.busy()
    }

    /// 这一帧的事件 → 改本地那一份、发请求。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        let ai = f.ai;
        self.requests.extend(events.iter().filter_map(|e| self.export.handle(e)));
        self.requests.extend(events.iter().filter_map(|e| self.library.handle(e)));
        let Some(look) = self.look.as_mut() else { return };
        let mut out = Vec::new();
        let text = |path: &'static [&'static str], v: &str| Request::SetLook(path, Value::String(v.to_string()));
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("back") => self.back_asked = true,
                Event::Clicked(i) => {
                    let picked = |ctl: Ctl, n: usize| (0..n).find(|k| i == id(&format!("{}:{k}", ctl.name())));
                    let fonts = &look.fonts.choices;
                    if let Some(k) = picked(Ctl::FontTitle, fonts.len()) {
                        look.fonts.title = fonts[k][0].clone();
                        out.push(text(&["fonts", "title"], &look.fonts.title));
                    } else if let Some(k) = picked(Ctl::FontBody, fonts.len()) {
                        look.fonts.body = fonts[k][0].clone();
                        out.push(text(&["fonts", "body"], &look.fonts.body));
                    } else if let Some(k) = picked(Ctl::Desk, look.styles.len()) {
                        look.style = look.styles[k][0].clone();
                        out.push(text(&["look", "style"], &look.style));
                    } else if let Some(k) = picked(Ctl::Conn(0), CONNS.len()) {
                        out.push(Request::SetBackend(CONNS[k].1));
                    } else if let Some(url) = (0..CONNS.len()).find(|k| i == id(&format!("install:{k}"))).and_then(|k| CONNS[k].1.local()).map(|l| ai.install[l as usize].clone()) {
                        // 官方安装页交给系统浏览器（ShellExecute 可能要一会儿，不在界面线程上等）。
                        std::thread::spawn(move || opener::open_browser(&url).inspect_err(|e| eprintln!("打不开安装页：{e}")));
                    } else if i == id(Ctl::Routine.name()) {
                        // 开：先用时刻表第一个；关：空。
                        let time = if ai.organize.is_empty() { ai.times.first().cloned().unwrap_or_default() } else { String::new() };
                        out.push(Request::SetOrganize(time));
                    } else if i == id("key-change") {
                        self.key_open = true;
                        self.key_fresh = true;
                    } else if i == id("key-cancel") {
                        self.key_open = false;
                        self.key_fresh = false;
                        self.key_draft.clear();
                    } else if i == id("key-save") && !self.key_draft.trim().is_empty() {
                        out.push(Request::SetKey(std::mem::take(&mut self.key_draft)));
                        self.key_open = false;
                        self.key_fresh = false;
                    }
                }
                Event::Picked(i, k) if i == id(Ctl::Size.name()) => {
                    if let Some((_, f)) = look.fonts.sizes.get(k) {
                        let f = *f;
                        look.fonts.size = f;
                        out.push(Request::SetLook(&["fonts", "size"], Value::Float(f)));
                    }
                }
                Event::Picked(i, k) if i == id(Ctl::Chat.name()) || i == id(Ctl::RoutineModel.name()) => {
                    let task = if i == id(Ctl::Chat.name()) { kb_ai::Task::Chat } else { kb_ai::Task::Routine };
                    out.extend(ai.choices.get(k).map(|m| Request::SetModel(task, m.clone())));
                }
                Event::Picked(i, k) if i == id(Ctl::Organize.name()) => {
                    out.extend(ai::organize_choices(&ai.times, &ai.organize).get(k).map(|t| Request::SetOrganize(t.clone())));
                }
                _ => {}
            }
        }
        self.requests.extend(out);
    }

    /// 密钥输入框（egui，打在这一帧摆好的框上）：密码样式不回显，没打字时提示已存密钥的末四位；回车、Tab、点外面、Esc = 存（空的不存）。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        let (theme, dpr, tail) = (f.theme, f.dpr, f.ai.key_tail.as_deref());
        let Some(rect) = self.key_rect.filter(|_| self.key_open) else { return };
        let pad = theme.ui_style("input", &[]).padding * dpr;
        let rect = [rect[0] + pad, rect[1], rect[2] - pad, rect[3]];
        let hint = theme.ui_style("input_hint", &[]).title;
        let text = &mut self.key_draft;
        let resp = crate::egui_layer::line_field(ctx, "settings-key-area", rect, theme, dpr, "input", |ui, size| {
            let mut edit = crate::egui_layer::bare(egui::TextEdit::singleline(text)).password(true).id(egui::Id::unique("settings-key"));
            if let Some(t) = tail {
                edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(crate::egui_layer::color32(hint.color.0).gamma_multiply(hint.opacity)));
            }
            ui.add_sized(size, edit)
        });
        let was_fresh = self.key_fresh;
        crate::egui_layer::focus_once(&resp, &mut self.key_fresh);
        if was_fresh {
            return;
        }
        match crate::egui_layer::ending(ctx, &resp) {
            crate::egui_layer::Ending::Commit => {
                if !self.key_draft.trim().is_empty() {
                    self.requests.push(Request::SetKey(std::mem::take(&mut self.key_draft)));
                } else {
                    self.key_draft.clear();
                }
                self.key_open = false;
            }
            crate::egui_layer::Ending::Keep => {}
        }
    }

    /// 页上点了什么，发给命令线程的请求（导出选位置的框在自己的线程上，关着页也要收）。
    fn take(&mut self) -> Vec<Effect> {
        self.export.poll();
        self.requests.extend(self.library.poll());
        let back = std::mem::take(&mut self.back_asked).then_some(Effect::Back);
        self.requests.drain(..).map(Effect::Send).chain(back).collect()
    }
}


/// 三张小桌面各自的颜色：每种风格按内置主题 + 那一份 styles/ 合一份，读 `[ui.settings_desk*]` 三段的底色。
/// 合不出来的那张画成透明并写日志。
fn desk_colors(names: &[String]) -> Vec<[Color; 3]> {
    names.iter().map(|name| {
        let t = kb_theme::load_with(&[], &[kb_theme::style_layer(name)], &[]).inspect_err(|e| eprintln!("小桌面 {name} 合不出主题：{e}")).ok();
        let fill = |part: &str| t.as_ref().map_or([0.0; 4], |t| t.ui_style(part, &[]).fill.0);
        [fill("settings_desk"), fill("settings_desk_card"), fill("settings_desk_sticky")]
    }).collect()
}
