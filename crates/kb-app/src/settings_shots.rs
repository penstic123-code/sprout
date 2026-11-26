//! 设置页的离屏截图（`kb-app --fake --shots settings <目录>`，ui-redesign.md「设置规矩」，对照样张 `?s=settings&v=j`）：
//! 设置用编进程序的默认值、AI 用默认模型名（截图没有命令线程）；两种窗口各一张顶上、一张翻到底，再加一张深色桌面。
//! 每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 设置页那一层 + 导航 → 合成（白板被设置页盖住，不画）。

use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    ai::AiInfo,
    chat::ChatPane,
    layers::{self, Pass},
    page::{Nav, Opens},
    settings::Look,
    settings_page::{In, SettingsPage},
    shots::{Env, SIZES, Shooter},
    themes::Files,
};

pub fn run(c: &Env) {
    let mut s = Shooter::new(&c.snap, c.dir);
    let warm: Theme = c.files.load().expect("主题有错");
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        shoot(&mut s, &warm, &c.files.style, size, 0.0, &format!("{tag}-top"), &|_| {});
        shoot(&mut s, &warm, &c.files.style, size, f32::MAX, &format!("{tag}-bottom"), &|_| {});
    }
    let dark = Files { layers: c.files.layers.clone(), fonts: c.files.fonts.clone(), style: "dark".into() };
    shoot(&mut s, &dark.load().expect("深色主题有错"), "dark", SIZES[0], 0.0, &format!("{}x{}-dark", SIZES[0].0, SIZES[0].1), &|_| {});
}

/// 画一张：style 是这张用的桌面（设置页上亮它），scroll 往下翻多少（太多就停在底）；fill 在页开着之后、画之前改页上的状态（导出的三态截图用）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn shoot(s: &mut Shooter, theme: &Theme, style: &str, size: (u32, u32, f64), scroll: f32, name: &str, fill: &dyn Fn(&mut SettingsPage)) {
    let (w, h, dpr) = size;
    let (win, d) = ([w as f32, h as f32], dpr as f32);
    let mut nav = Nav::new();
    nav.current = nav.rows.iter().position(|r| matches!(r.opens, Opens::Settings)).expect("页面表里有设置");
    let mut look = Look::load(None).expect("默认外观设置");
    look.style = style.into();
    let mut page = SettingsPage::default();
    page.set_look(&look);
    page.show();
    page.scroll_to(scroll);
    fill(&mut page);
    let ai_settings = kb_ai::Settings::load(None).expect("默认 AI 设置");
    let c = &ai_settings.claude;
    let ai = AiInfo { model: c.task.chat.model.clone(), routine: c.task.routine.model.clone(), choices: c.conn.choices.clone(), key_tail: Some("a1b2".into()), organize: ai_settings.organize.time.clone(), ..AiInfo::default() };
    let mut pane = ChatPane { ai: ai.clone(), ..ChatPane::default() };
    let snap = std::sync::Arc::new(kb_domain::Snapshot::default());
    let input = Input::default();
    let pass = Pass { theme, input: &input, dpr: d, now: 0.0, reduced: true, win, search: None, zen: false };
    let f = In { theme, area: layers::board_area(theme, false, win, d), input: &input, dpr: d, ai: &ai };
    let mut ui = UiState::default();
    // 两帧：第一帧量出内容高、把翻页夹到底，第二帧照样画（样张块的拿起也走完）。
    let mut list = None;
    for _ in 0..2 {
        let (_, out) = layers::run(&pass, &mut ui, &mut nav, |ui| {
            ui.layer(layers::CHAT, |ui| pane.frame(ui, &snap, theme, win, d));
            ui.layer(layers::SETTINGS, |ui| page.frame(ui, &f));
        });
        list = Some(out.list);
    }
    s.save(name, &list.expect("画了两帧"), [w, h]);
}
