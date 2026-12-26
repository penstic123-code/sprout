//! 设置页（restyle-v3.md S5，ui-redesign.md「设置规矩」，editor.md「设置页」）：导航右上的设置进来，盖住白板露出来的那块（同闪卡页，聊天面板留着）。
//! 小节：字体、外观、AI、知识库、导出（画笔和墨色不在这里，在白板工具条的画笔小纸里，ink_pop.rs）。控件只四种：样张块、分段、拨钮、"名字 …… 值"（每日整理是拨钮，开了才出整理时间；模型显示快 / 均衡 / 强）。改了立即生效，没有保存钮：
//! 每一下都发给命令线程（ops.rs `SetLook` / `SetModel` / `SetOrganize` / `SetKey`），由它写知识库的 settings.toml，写完回新的一份；
//! 字体、桌面由外壳换主题层（window.rs → themes.rs）。这里先按点的那一下显示（`look` 是本地一份），回来的那份再盖上。
//! 备份与同步一节等 B 系列有了再出，现在不画（不放假数据）；导出一节在 export.rs（状态、画、点击都在那里）。
//! 摆放在 place.rs（唯一的函数），画在 view.rs。

mod conn;
mod export;
mod library;
mod place;
mod view;

use kb_scene::draw::{Color, Rect};
use kb_ui::{Event, Ui};
use toml::Value;

use crate::{ai, background::Keyed, me_data::MeData, ops::Request, overlays::{Effect, Overlay, PageIn}, settings::Look};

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
    DragMode,
    QuickKey,
    CloseTray,
    /// AI 连接的选择条；下面那一行（缺什么补什么，conn.rs `Fix`）。
    Conn,
    Fix,
    /// 聊天一行：强度 + 模型。
    Chat,
    RoutineModel,
    Routine,
    Organize,
    AiSpend,
    ExportWhat,
    ExportDir,
    ExportRun,
    /// 知识库一节那一行（library.rs）、快照备份行及统计。
    Lib,
    LibBackup,
    NoteStats,
}

impl Ctl {
    fn name(self) -> &'static str {
        match self {
            Ctl::FontTitle => "font_title",
            Ctl::FontBody => "font_body",
            Ctl::Size => "size",
            Ctl::Desk => "desk",
            Ctl::DragMode => "drag_mode",
            Ctl::QuickKey => "quick_key",
            Ctl::CloseTray => "close_tray",
            Ctl::Chat => "chat",
            Ctl::Conn => "conn",
            Ctl::Fix => "fix",
            Ctl::RoutineModel => "routine_model",
            Ctl::Routine => "routine",
            Ctl::Organize => "organize",
            Ctl::AiSpend => "ai_spend",
            Ctl::ExportWhat => "export_what",
            Ctl::ExportDir => "export_dir",
            Ctl::ExportRun => "export_run",
            Ctl::Lib => "lib",
            Ctl::LibBackup => "lib_backup",
            Ctl::NoteStats => "note_stats",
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

/// 小节表：摆放和画都按它走，加一项只改这里。
fn sections(look: &Look, ai: &ai::AiInfo, key_open: bool) -> Vec<Section> {
    let fonts = look.fonts.choices.len();
    vec![
        Section { name: "字体", blocks: vec![Block::Sub("标题"), Block::Tiles(Ctl::FontTitle, fonts), Block::Sub("正文"), Block::Tiles(Ctl::FontBody, fonts), Block::Row("字号", Ctl::Size)] },
        Section { name: "外观", blocks: vec![Block::Tiles(Ctl::Desk, look.styles.len()), Block::Row("空白处拖动", Ctl::DragMode), Block::Row("全局速记", Ctl::QuickKey), Block::Row("关闭退到托盘", Ctl::CloseTray)] },
        Section { name: "AI", blocks: ai_blocks(ai, key_open) },
        Section { name: "知识库", blocks: vec![Block::Row("", Ctl::Lib), Block::Row("快照备份", Ctl::LibBackup), Block::Row("记录统计", Ctl::NoteStats)] },
        Section { name: "导出", blocks: vec![Block::Row("内容", Ctl::ExportWhat), Block::Row("位置", Ctl::ExportDir), Block::Row("", Ctl::ExportRun)] },
    ]
}

/// AI 一节：连接选择条，缺什么补什么那一行（不缺就没有），聊天（强度 + 模型），整理用的模型（Codex 没有），每日整理（开关，开了才出时间），本月花费。
fn ai_blocks(ai: &ai::AiInfo, key_open: bool) -> Vec<Block> {
    let fix = conn::fix(ai, key_open).map(|f| Block::Row(f.label(), Ctl::Fix));
    let routine = ai.routine.is_some().then_some(Block::Row("整理用", Ctl::RoutineModel));
    let organize = (!ai.organize.is_empty()).then_some(Block::Row("整理时间", Ctl::Organize));
    [Block::Row("连接", Ctl::Conn)]
        .into_iter()
        .chain(fix)
        .chain([Block::Row("聊天", Ctl::Chat)])
        .chain(routine)
        .chain([Block::Row("每日整理", Ctl::Routine)])
        .chain(organize)
        .chain([Block::Row("本月花费", Ctl::AiSpend)])
        .collect()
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
    /// 密钥编辑和它的框在哪（egui 打在上面）。
    key: KeyEdit,
    key_rect: Option<Rect>,
    requests: Vec<Request>,
    quick_notice: Option<String>,
    /// 导出一节的状态（export.rs）；进度由外壳按后台推来的回复写 `export.phase`。
    pub export: Export,
    /// 知识库一节的状态（library.rs）。
    library: library::Library,
    /// 本月 AI 花费与卡片记录统计（打开页与快照更新时向命令线程取）。
    stats: Option<MeData>,
    asked_stats: Option<u64>,
}

/// 密钥编辑：在换（输入框开着）、刚打开待聚焦、打的字。
#[derive(Default)]
struct KeyEdit {
    open: bool,
    fresh: bool,
    draft: String,
}

impl KeyEdit {
    /// 收起：草稿和「刚点开」一并清掉。
    fn close(&mut self) {
        *self = Self::default();
    }
}

impl SettingsPage {
    pub fn show(&mut self) {
        self.open = true;
        self.asked_stats = None;
    }

    /// 命令线程写完设置回来的那一份（启动时 `Reply::Opened` 也带一份）。
    pub fn set_look(&mut self, look: &Look) {
        self.look = Some(look.clone());
    }

    /// 命令线程回来的统计摘要（`Reply::Stats`）。
    pub fn set_stats(&mut self, data: MeData) {
        self.stats = Some(data);
    }

    /// 截图用：小桌面颜色现算好（离屏截图只有两帧，等不了后台线程）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn desks_now(&mut self) {
        let names: Vec<String> = self.look.iter().flat_map(|l| l.styles.iter().map(|[name, _]| name.clone())).collect();
        self.desks = Some(desk_colors(&names));
    }

    /// 截图用：知识库一节不读本机的最近列表；open = ⋯ 菜单打开。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn library_for_shot(&mut self, open: bool) {
        self.library.for_shot(open);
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
        self.key.close();
    }

    fn blur(&mut self) {
        self.key.close();
    }

    fn back(&mut self) -> bool {
        if self.library.close_menu() {
            return true;
        }
        if !self.key.open {
            return false;
        }
        self.key.close();
        true
    }

    /// 画一帧（滚动是 `ui.scroll`：跟着滚轮一帧到位，没有动画）。
    fn frame(&mut self, ui: &mut Ui, p: &PageIn) -> bool {
        ui.surface(id("page"), p.area, "settings");
        if self.asked_stats != Some(p.snap.rev) {
            self.asked_stats = Some(p.snap.rev);
            self.requests.push(Request::Stats);
        }
        let Some(look) = &self.look else { return false };
        self.library.refresh(p.root);
        let secs = sections(look, p.ai, self.key.open);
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
            self.key_rect = view::draw(ui, p, look, &secs, &places, desks, self.key.open, &self.export, &mut self.library, self.stats.as_ref(), &mut self.measure);
        });
        self.work.busy()
    }

    /// 这一帧的事件 → 改本地那一份、发请求。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        let ai = f.ai;
        self.requests.extend(events.iter().filter_map(|e| self.export.handle(e)));
        self.requests.extend(self.library.handle(events));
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
                    } else if i == id(Ctl::Fix.name()) {
                        let local = ai.conns.chosen.local().map(|l| l as usize);
                        match conn::fix(ai, self.key.open).zip(local) {
                            // 官方安装页交给系统浏览器（ShellExecute 可能要一会儿，不在界面线程上等）。
                            Some((conn::Fix::Install, l)) => {
                                let url = ai.install[l].clone();
                                std::thread::spawn(move || opener::open_browser(&url).inspect_err(|e| eprintln!("打不开安装页：{e}")));
                            }
                            Some((conn::Fix::SignIn, l)) => crate::terminal::run(&ai.sign_in[l]),
                            _ => {}
                        }
                    } else if i == id(Ctl::CloseTray.name()) {
                        look.close_tray = !look.close_tray;
                        out.push(Request::SetLook(&["quick", "close_tray"], Value::Boolean(look.close_tray)));
                    } else if i == id(Ctl::Routine.name()) {
                        // 开：先用时刻表第一个；关：空。
                        let time = if ai.organize.is_empty() { ai.times.first().cloned().unwrap_or_default() } else { String::new() };
                        out.push(Request::SetOrganize(time));
                    } else if i == id("key-cancel") {
                        self.key.close();
                    } else if i == id("key-save") && !self.key.draft.trim().is_empty() {
                        out.push(Request::SetKey(std::mem::take(&mut self.key.draft)));
                        self.key.close();
                    }
                }
                Event::Picked(i, k) if i == id(Ctl::Size.name()) => {
                    if let Some((_, f)) = look.fonts.sizes.get(k) {
                        let f = *f;
                        look.fonts.size = f;
                        out.push(Request::SetLook(&["fonts", "size"], Value::Float(f)));
                    }
                }
                // 再点一下已选中的"密钥"档 = 换密钥；切到别的连接时立即清掉未提交的密钥草稿，避免同帧失焦写进新后端。
                Event::Picked(i, k) if i == id(Ctl::Conn.name()) => match conn::CONNS.get(k) {
                    Some(b) if *b == ai.conns.chosen && b.local().is_none() => (self.key.open, self.key.fresh) = (true, true),
                    Some(b) => {
                        if *b != ai.conns.chosen {
                            self.key.draft.clear();
                            self.key.close();
                            self.key_rect = None;
                        }
                        out.push(Request::SetBackend(*b));
                    }
                    None => {}
                },
                Event::Picked(i, k) if i == id("effort") => out.extend(ai.efforts.get(k).map(|e| Request::SetEffort(e.clone()))),
                Event::Picked(i, k) if i == id(Ctl::Chat.name()) || i == id(Ctl::RoutineModel.name()) => {
                    let task = if i == id(Ctl::Chat.name()) { kb_ai::Task::Chat } else { kb_ai::Task::Routine };
                    out.extend(ai.choices.get(k).map(|m| Request::SetModel(task, m.clone())));
                }
                Event::Picked(i, n) if i == id(Ctl::DragMode.name()) => {
                    look.drag_marquee = n == 1;
                    out.push(Request::SetLook(&["look", "drag_marquee"], Value::Boolean(look.drag_marquee)));
                }
                Event::Picked(i, k) if i == id(Ctl::QuickKey.name()) => {
                    if let Some([key, _]) = look.quick_options().get(k) {
                        if let Err(message) = crate::hotkey::check_change(&look.quick_hotkey, key) {
                            self.quick_notice = Some(message);
                        } else if *key != look.quick_hotkey {
                            look.quick_hotkey = key.clone();
                            out.push(text(&["quick", "hotkey"], &look.quick_hotkey));
                        }
                    }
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
        let show = self.key.open || (f.ai.conns.chosen.local().is_none() && tail.is_none());
        let Some(rect) = self.key_rect.filter(|_| show) else { return };
        let pad = theme.ui_style("input", &[]).padding * dpr;
        let rect = [rect[0] + pad, rect[1], rect[2] - pad, rect[3]];
        let hint = theme.ui_style("input_hint", &[]).title;
        let text = &mut self.key.draft;
        let resp = crate::egui_layer::line_field(ctx, "settings-key-area", rect, theme, dpr, "input", |ui, size| {
            let mut edit = crate::egui_layer::bare(egui::TextEdit::singleline(text)).password(true).id(egui::Id::unique("settings-key"));
            if let Some(t) = tail {
                edit = edit.hint_text(egui::RichText::new(format!("••••{t}")).color(crate::egui_layer::color32(hint.color.0).gamma_multiply(hint.opacity)));
            }
            ui.add_sized(size, edit)
        });
        let was_fresh = self.key.fresh;
        crate::egui_layer::focus_once(&resp, &mut self.key.fresh);
        if was_fresh {
            return;
        }
        match crate::egui_layer::ending(ctx, &resp) {
            crate::egui_layer::Ending::Commit => {
                if !self.key.draft.trim().is_empty() {
                    self.requests.push(Request::SetKey(std::mem::take(&mut self.key.draft)));
                }
                self.key.close();
            }
            crate::egui_layer::Ending::Keep => {}
        }
    }

    /// 页上点了什么，发给命令线程的请求（导出选位置的框在自己的线程上，关着页也要收）。
    fn take(&mut self) -> Vec<Effect> {
        self.export.poll();
        self.requests.extend(self.library.poll());
        let back = std::mem::take(&mut self.back_asked).then_some(Effect::Back);
        self.requests.drain(..).map(Effect::Send).chain(self.quick_notice.take().map(Effect::Notice)).chain(back).collect()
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::Snapshot;
    use kb_ui::{Event, Input};

    use super::*;

    #[test]
    fn settings_sections_include_close_tray_and_snapshot_backup_and_toggle_updates_look() {
        let look = Look::load(None).expect("默认外观设置");
        let ai_cfg = kb_ai::Settings::load(None).expect("默认 AI 设置");
        let ai_info = ai::AiInfo::of(&ai_cfg, kb_ai::Conns::default());
        let secs = sections(&look, &ai_info, false);

        assert!(secs.iter().any(|s| s.name == "外观" && s.blocks.iter().any(|b| matches!(b, Block::Row("空白处拖动", Ctl::DragMode)))));
        assert!(secs.iter().any(|s| s.name == "外观" && s.blocks.iter().any(|b| matches!(b, Block::Row("关闭退到托盘", Ctl::CloseTray)))));
        assert!(secs.iter().any(|s| s.name == "知识库" && s.blocks.iter().any(|b| matches!(b, Block::Row("快照备份", Ctl::LibBackup)))));

        let mut page = SettingsPage::default();
        page.set_look(&look);
        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let feeds = kb_domain::view::Feeds::default();
        let comps = crate::comps::Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let space = crate::vault::space(&settings);
        let f = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai_info,
            import: &crate::transfer::Phase::Idle,
            floats: false,
        };

        let look = page.look.as_mut().unwrap();
        look.quick_hotkey = "Ctrl+Alt+Q".into();
        look.quick_choices = vec![["Space".into(), "无效键".into()], ["".into(), "关闭".into()]];
        page.handle(&[Event::Picked(id(Ctl::QuickKey.name()), 1)], &f);
        assert_eq!(page.look.as_ref().unwrap().quick_hotkey, "Ctrl+Alt+Q");
        assert!(matches!(page.take().as_slice(), [Effect::Notice(_)]));
        page.handle(&[Event::Picked(id(Ctl::QuickKey.name()), 2)], &f);
        assert_eq!(page.look.as_ref().unwrap().quick_hotkey, "");
        assert!(matches!(page.take().as_slice(), [Effect::Send(Request::SetLook(path, Value::String(key)))] if *path == ["quick", "hotkey"] && key.is_empty()));

        page.handle(&[Event::Clicked(id(Ctl::CloseTray.name()))], &f);
        assert!(!page.look.as_ref().unwrap().close_tray);
        let sent = page.take();
        assert!(sent.iter().any(|e| matches!(
            e,
            Effect::Send(Request::SetLook(path, Value::Boolean(false))) if *path == ["quick", "close_tray"]
        )));

        page.handle(&[Event::Picked(id(Ctl::DragMode.name()), 1)], &f);
        assert!(page.look.as_ref().unwrap().drag_marquee);
        let sent = page.take();
        assert!(sent.iter().any(|e| matches!(
            e,
            Effect::Send(Request::SetLook(path, Value::Boolean(true))) if *path == ["look", "drag_marquee"]
        )));
    }

    #[test]
    fn key_field_mounts_when_no_key_saved_and_switch_backend_clears_draft() {
        let look = Look::load(None).expect("默认外观设置");
        let mut ai_cfg = kb_ai::Settings::load(None).expect("默认 AI 设置");
        ai_cfg.ai.chat_backend = kb_ai::ChatBackend::Gemini;
        let conns = kb_ai::Conns::now(kb_ai::ChatBackend::Gemini, [false; kb_ai::ChatBackend::COUNT], None, true);
        let ai_info = ai::AiInfo::of(&ai_cfg, conns);
        assert!(ai_info.key_tail.is_none());

        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let feeds = kb_domain::view::Feeds::default();
        let comps = crate::comps::Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let space = crate::vault::space(&settings);
        let f = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai_info,
            import: &crate::transfer::Phase::Idle,
            floats: false,
        };

        let mut page = SettingsPage::default();
        page.set_look(&look);
        page.key_rect = Some([400.0, 200.0, 640.0, 232.0]);
        assert!(!page.key.open);

        // 首次切到无密钥连接（key.open == false，key_tail == None）时，field() 必须挂载 egui::TextEdit 且不抢焦点。
        let ctx = egui::Context::default();
        crate::egui_layer::focus_rules(&ctx);
        let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| page.field(ctx, &f));
        out.textures_delta.clear();
        assert!(ctx.read_response(egui::Id::unique("settings-key")).is_some(), "应挂载密钥输入框");
        assert!(ctx.memory(|m| m.focused()).is_none(), "不应强抢焦点");

        // 在当前后端输入草稿但未按回车，直接点击切换到 DeepSeek：应清空草稿且绝不发 SetKey。
        page.key.draft = "gemini-secret-draft".into();
        let deepseek_idx = conn::CONNS.iter().position(|b| *b == kb_ai::ChatBackend::DeepSeek).unwrap();
        page.handle(&[Event::Picked(id(Ctl::Conn.name()), deepseek_idx)], &f);
        let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| page.field(ctx, &f));
        out.textures_delta.clear();
        assert!(page.key.draft.is_empty());
        assert!(!page.key.open);
        let sent = page.take();
        assert!(sent.iter().any(|e| matches!(e, Effect::Send(Request::SetBackend(kb_ai::ChatBackend::DeepSeek)))));
        assert!(!sent.iter().any(|e| matches!(e, Effect::Send(Request::SetKey(_)))));
    }
}
