//! 设置页的离屏截图（`kb-app --fake --shots settings <目录>`，ui-redesign.md「设置规矩」，对照样张 `?s=settings&v=j`）：
//! 设置用编进程序的默认值、AI 用默认模型名（截图没有命令线程）；两种窗口各一张顶上、一张翻到底，再加一张深色桌面。
//! AI 连接用排好的样子（截图不去查本机装了什么）：平常是选中的 Claude Code 已登录；另有翻到 AI 一节的几张：`-ai-signin`（未登录，出"去登录"）、
//! `-ai-nokey`（选密钥、没存密钥，出输入框）、`-ai-key`（密钥已存，下面什么也没有；点一下选中的"密钥"档才换）、`-ai-codex`（Codex 没装，出"去安装"），和翻到知识库一节、⋯ 菜单开着的 `-lib-menu`。
//! 每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 设置页那一层 + 导航 → 合成（白板被设置页盖住，不画）。

use kb_ai::{ChatBackend, Conns, State};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    ai::AiInfo,
    chat::ChatPane,
    page::{Nav, Opens},
    settings::Look,
    overlays::{Overlay, PageIn},
    settings_page::SettingsPage,
    shots::{NARROW, Rig, Env, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let mut s = Shooter::new(&c.snap, c.dir);
    let warm: Theme = c.files.load().expect("主题有错");
    for size in SIZES.into_iter().chain([NARROW]) {
        let tag = crate::shots::tag(size);
        shoot(&mut s, &warm, &c.files.style, size, 0.0, &format!("{tag}-top"), &|_| {});
        shoot(&mut s, &warm, &c.files.style, size, f32::MAX, &format!("{tag}-bottom"), &|_| {});
    }
    let cool = c.files.with_style("cool");
    shoot(&mut s, &cool.load().expect("冷灰主题有错"), "cool", SIZES[0], 0.0, &format!("{}-cool", crate::shots::tag(SIZES[0])), &|_| {});
    let dark = c.files.with_style("dark");
    shoot(&mut s, &dark.load().expect("深色主题有错"), "dark", SIZES[0], 0.0, &format!("{}-dark", crate::shots::tag(SIZES[0])), &|_| {});
    // 翻到 AI 一节、知识库一节（大概在页中间）。
    let ai = |chosen, states| Conns::new(chosen, states);
    let cases = [
        ("ai-signin", ai(ChatBackend::ClaudeCode, [State::Missing, State::NoLogin, State::Ready, State::Missing, State::Missing, State::Missing]), true),
        ("ai-nokey", ai(ChatBackend::Api, [State::Missing, State::Ready, State::NoLogin, State::Missing, State::Missing, State::Missing]), false),
        ("ai-key", ai(ChatBackend::Api, [State::Ready, State::Checking, State::Missing, State::Missing, State::Missing, State::Missing]), true),
        ("ai-codex", ai(ChatBackend::Codex, [State::Ready, State::Ready, State::Missing, State::Missing, State::Missing, State::Ready]), true),
        ("ai-gemini", ai(ChatBackend::Gemini, [State::Ready, State::Ready, State::NoLogin, State::Missing, State::Ready, State::Missing]), true),
    ];
    for size in [SIZES[0], NARROW] {
        let tag = crate::shots::tag(size);
        for (name, conns, key) in &cases {
            shoot_with(&mut s, &warm, &c.files.style, size, AI_AT * size.2 as f32, &format!("{tag}-{name}"), &|_| {}, conns, *key, false);
        }
        shoot_with(&mut s, &warm, &c.files.style, size, LIB_AT * size.2 as f32, &format!("{tag}-lib-menu"), &|_| {}, &shown(), true, false);
    }
    // 最小窗口里聊天栏拖到最宽：设置页只剩露出来那一块。
    shoot_with(&mut s, &warm, &c.files.style, NARROW, 0.0, "800x560-wide-chat", &|_| {}, &shown(), true, true);
}

/// AI 一节在页上大概的位置（逻辑像素往下翻多少，乘上缩放才是翻页要的物理像素）。
const AI_AT: f32 = 604.0;
/// 知识库一节的位置。
const LIB_AT: f32 = 944.0;

/// 平常截图里 AI 连接各档的样子。
fn shown() -> Conns {
    Conns::new(ChatBackend::ClaudeCode, [State::Ready, State::Ready, State::NoLogin, State::Missing, State::Missing, State::Missing])
}

/// 画一张：style 是这张用的桌面（设置页上亮它），scroll 往下翻多少（太多就停在底）；fill 在页开着之后、画之前改页上的状态（导出的三态截图用）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn shoot(s: &mut Shooter, theme: &Theme, style: &str, size: (u32, u32, f64), scroll: f32, name: &str, fill: &dyn Fn(&mut SettingsPage)) {
    shoot_with(s, theme, style, size, scroll, name, fill, &shown(), true, false);
}

#[allow(clippy::too_many_arguments)]
fn shoot_with(s: &mut Shooter, theme: &Theme, style: &str, size: (u32, u32, f64), scroll: f32, name: &str, fill: &dyn Fn(&mut SettingsPage), conns: &Conns, key: bool, wide_chat: bool) {
    let mut nav = Nav::new();
    nav.mark(Opens::Settings);
    let mut look = Look::load(None).expect("默认外观设置");
    look.style = style.into();
    let mut page = SettingsPage::default();
    page.set_look(&look);
    page.desks_now();
    page.show();
    page.set_stats(sample_stats());
    page.scroll_to(scroll);
    page.library_for_shot(name.ends_with("lib-menu"));
    fill(&mut page);
    let ai_settings = kb_ai::Settings::load(None).expect("默认 AI 设置");
    let ai = std::sync::Arc::new(AiInfo { key_tail: key.then(|| "a1b2".into()), ..AiInfo::of(&ai_settings, conns.clone()) });
    let snap = std::sync::Arc::new(kb_domain::Snapshot::default());
    let input = Input::default();
    let f = PageIn { ai: &ai, reduced: true, root: Some(std::path::Path::new("D:/笔记/Sprout")), ..crate::shots::page_in(theme, &snap, &input, size) };
    let (pane, f) = if wide_chat { crate::shots::widest_chat(f) } else { (ChatPane::default(), f) };
    let mut cover = Rig::new(nav, ChatPane { ai: ai.clone(), ..pane });
    // 两帧：第一帧量出内容高、把翻页夹到底，第二帧照样画（样张块的拿起也走完）。
    let mut list = None;
    for _ in 0..2 {
        let (out, _) = cover.frame(&f, false, |ui| page.frame(ui, &f));
        list = Some(out.list);
    }
    s.save(name, &list.expect("画了两帧"), [size.0, size.1]);
}

fn sample_stats() -> crate::me_data::MeData {
    use crate::me_data::{MeData, TaskSum};
    MeData {
        total: 1284,
        month: 118,
        streak: 37,
        tasks: [TaskSum { requests: 245, cost: 11.40 }, TaskSum { requests: 25, cost: 7.50 }],
    }
}
