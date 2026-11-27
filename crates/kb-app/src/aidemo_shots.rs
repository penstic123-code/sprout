//! AI 演示的聊天栏截图（chat_shots.rs 调用，进 `--shots chat`；design/ai-demo.md）：选中的小片、星芒片（安静 / 点亮）、星芒菜单、
//! 全部白板列表（带搜索词）、演示条和步骤片（讲完 / 正在讲）、拖宽中途、拖过最窄（松手前写"收起"、松手后收起）。
//! 演示条用真跑的一轮假模型（两次 `demo_step`，报一共三步），走 kb-ai 会话循环和命令层，写进 chat_shots 开的临时库。

use std::sync::{Arc, atomic::AtomicBool};

use kb_ai::{Chat, SessionEvent, Settings, Target, providers};
use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    ai::AiInfo,
    chat::ChatPane,
    chat_shots::{shoot, shoot_in},
    layers,
    shots::Shooter,
};

/// 演示那一轮的事件和它用的会话。
pub struct Demo {
    session: Id,
    events: Vec<SessionEvent>,
    /// 空脚本的会话循环：给"还在讲"那张挂一轮没收尾的（它的事件截图里不取）。
    idle: Arc<Chat>,
}

/// 跑一轮演示：区域里的两张卡各讲一步，AI 报一共三步（第三步没讲到，画成空心）。
pub fn turn(engine: &Arc<Engine>, settings: &Settings, region: Id) -> Option<Demo> {
    let snap = engine.store().snapshot();
    let cards: Vec<String> = snap.instances.iter().filter(|i| i.region == region && i.parent.is_none()).map(|i| i.node.to_string()).take(2).collect();
    let [a, b] = <[String; 2]>::try_from(cards).ok()?;
    let script = providers::Fake::new(vec![
        vec![
            providers::text("我分三步讲，先摆前两步。"),
            providers::call("s1", "demo_step", serde_json::json!({ "title": "先看想法", "cards": [a], "total": 3, "board": "神经网络怎么学" })),
            providers::call("s2", "demo_step", serde_json::json!({ "title": "再看例子", "cards": [b] })),
        ],
        vec![providers::text("前两步在演示板上了，第三步下回讲。")],
    ]);
    let chat = Chat::new(engine.clone(), Arc::new(script), Arc::new(providers::Fake::new(vec![])), settings).ok()?;
    let session = chat.new_session("演示").ok()?;
    let mut events = Vec::new();
    chat.run(session, None, "一步一步讲讲这两张", &AtomicBool::new(false), &mut |e| events.push(e));
    let idle = Arc::new(Chat::new(engine.clone(), Arc::new(providers::Fake::new(vec![])), Arc::new(providers::Fake::new(vec![])), settings).ok()?);
    Some(Demo { session, events, idle })
}

/// 一种窗口大小下的全部 AI 演示截图。base：一轮之后的聊天栏；region：那一轮建的区域（选中它和里面两张卡）。
#[allow(clippy::too_many_arguments)]
pub fn chat(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), tag: &str, ai: &Arc<AiInfo>, base: &dyn Fn() -> ChatPane, region: Id, demo: Option<&Demo>) {
    let (dpr, win) = (size.2 as f32, [size.0 as f32, size.1 as f32]);
    let cards: Vec<Id> = snap.instances.iter().filter(|i| i.region == region && i.parent.is_none()).map(|i| i.id).take(2).collect();
    let picks: Vec<Id> = cards.iter().copied().chain([region]).collect();
    let typed = |p: &mut ChatPane| p.draft = "把这几个讲一遍".into();
    let on_board = |p: &mut ChatPane| p.set_board(picks.iter().copied(), Some(region));

    // 选中的小片 + 安静的星芒片（「★ 演示白板」）+ 打了一半的话。
    let mut sel = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    on_board(&mut sel);
    shoot(s, snap, theme, size, &format!("chat-picks-{tag}"), &mut sel, &[typed]);
    // 点掉一枚（×）：少一枚。
    sel.dismissed.insert(picks[0]);
    shoot(s, snap, theme, size, &format!("chat-picks-removed-{tag}"), &mut sel, &[]);
    // 星芒片点亮：目标是这块白板（区域名 + ×），选中的小片接在后面。
    let mut lit = ChatPane { ai: ai.clone(), entries: base().entries, target: Target::Board(region), ..ChatPane::default() };
    on_board(&mut lit);
    shoot(s, snap, theme, size, &format!("chat-star-lit-{tag}"), &mut lit, &[typed]);

    // 星芒菜单：点星芒片（先画一帧知道片在哪）。
    let mut menu = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    on_board(&mut menu);
    shoot(s, snap, theme, size, &format!("chat-star-quiet-{tag}"), &mut menu, &[]);
    let chip = menu.picker.drawn().0.expect("星芒片画了");
    let at = |p: [f32; 2], down: bool, pressed: bool, released: bool| Input { pointer: Some(p), down, pressed, released, ..Input::default() };
    let mid = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    let click = |p: [f32; 2]| [at(p, false, false, false), at(p, true, true, false), at(p, false, false, true), Input::default(), Input::default()];
    shoot_in(s, snap, theme, size, &format!("chat-star-menu-{tag}"), &mut menu, &[], &[[Input::default()].as_slice(), &click(mid(chip))].concat());
    // 菜单最后一行"全部白板"：列表打开，再写进一个搜索词（窗口里由 egui 打字）。
    let rect = menu.picker.drawn().1.expect("菜单画了");
    let (pad, ih) = (theme.ui_style("board_menu", &[]).padding * dpr, theme.ui_style("board_item", &[]).size[1] * dpr);
    let more = [(rect[0] + rect[2]) / 2.0, rect[3] - pad - ih / 2.0];
    shoot_in(s, snap, theme, size, &format!("chat-star-all-{tag}"), &mut menu, &[], &click(more));
    menu.picker.search = Some("神经".into());
    shoot(s, snap, theme, size, &format!("chat-star-search-{tag}"), &mut menu, &[]);

    // 演示条：讲完的（两步实底 + 一步空心），和这一轮还在讲的（最后一片墨色）。
    if let Some(d) = demo {
        let mut done = ChatPane { ai: ai.clone(), ..ChatPane::default() };
        done.entries.push(crate::chat::Entry::User("一步一步讲讲这两张".into()));
        for e in d.events.iter().cloned() {
            done.apply(e);
        }
        shoot(s, snap, theme, size, &format!("chat-steps-{tag}"), &mut done, &[]);
        let mut live = ChatPane { ai: ai.clone(), ..ChatPane::default() };
        live.entries.push(crate::chat::Entry::User("一步一步讲讲这两张".into()));
        for e in d.events.iter().filter(|e| !matches!(e, SessionEvent::Done(_))).cloned() {
            live.apply(e);
        }
        // 还在讲：挂上一轮还没收尾的会话（只为"正在讲"的样子；它的事件不取）。
        live.started(kb_domain::Session { id: d.session, title: String::new() }, d.idle.start(d.session, None, String::new(), Default::default(), Arc::new(|| {})), None);
        shoot(s, snap, theme, size, &format!("chat-steps-live-{tag}"), &mut live, &[]);
    }

    // 拖宽：抓住右边缘往左拖一截（面板变窄，细轨、刻度、宽度签）；再拖过最窄（签写"收起"）；松手后收起。
    let grip = |p: &ChatPane| layers::chat_grip(theme, layers::chat_panel(theme, p.side(theme).unwrap_or(0.0), win, dpr), dpr);
    let mut drag = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    let g = grip(&drag);
    let (x0, y) = ((g[0] + g[2]) / 2.0, (g[1] + g[3]) / 2.0);
    let width_x = |w: f32| layers::chat_panel(theme, 0.0, win, dpr)[0] + w * dpr;
    let narrow = width_x(theme.ui.chat_width.min + 40.0);
    let past = width_x(theme.ui.chat_width.min - theme.ui.chat_width.fold - 20.0);
    let press = [Input::default(), at([x0, y], false, false, false), at([x0, y], true, true, false)];
    shoot_in(s, snap, theme, size, &format!("chat-drag-{tag}"), &mut drag, &[], &[press.as_slice(), &[at([narrow, y], true, false, false)]].concat());
    let mut fold = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    shoot_in(s, snap, theme, size, &format!("chat-drag-fold-{tag}"), &mut fold, &[], &[press.as_slice(), &[at([past, y], true, false, false)]].concat());
    let mut gone = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    shoot_in(s, snap, theme, size, &format!("chat-drag-collapsed-{tag}"), &mut gone, &[], &[press.as_slice(), &[at([past, y], true, false, false), at([past, y], false, false, true), Input::default(), Input::default()]].concat());
}
