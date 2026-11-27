//! 聊天栏的离屏截图（`--shots chat`）：真的跑一轮假模型（走 kb-ai 的会话循环、命令层、写库），
//! 再把白板 + 聊天栏画成 PNG。四种样子 × 两种窗口：一轮之后、流式中途、没有密钥（设置面板开着）、侧栏收起。
//! 会往知识库里写会话和卡片，所以每次在系统临时目录里新开一个演示知识库跑，不碰打开的那个知识库。

use std::sync::{Arc, atomic::AtomicBool};

use serde_json::json;

use kb_ai::{Chat, ModelProvider, Settings, Status, providers};
use kb_domain::Snapshot;
use kb_scene::{DrawList};
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    ai::AiInfo,
    chat::{ChatPane, Entry},
    layers,
    shot_seed::{act, drafts},
    shots::{SIZES, Shooter, plain},
};

/// 一轮之前先放进去的两条（只显示，不发给模型）：看 Markdown 排版。
const ASK: &str = "神经网络怎么学习？";
const ANSWER: &str = "可以把它看成**反复试错**，有两个关键环节：\n- 前向传播：一层层往后算，得到预测\n- 反向传播：用 `loss` 倒推每个参数该往哪边调\n\n我把它们记到白板上。";

pub fn run(c: &crate::shots::Env) {
    let theme = &c.files.load().expect("主题有错");
    let s = &mut Shooter::new(&c.snap, c.dir);
    let dir = crate::shots::scratch("chat");
    let (vault, engine) = crate::vault::open(&dir);
    let feed = vault.feed();
    let settings = Settings::load(None).expect("默认设置");
    let fake = |p: Box<dyn ModelProvider>| Chat::new(engine.clone(), Arc::from(p), Arc::new(providers::Fake::new(vec![])), &settings).expect("会话循环");
    let ai = Arc::new(AiInfo { model: settings.claude.task.chat.model.clone(), routine: settings.claude.task.routine.model.clone(), choices: settings.claude.conn.choices.clone(), fake: true, organize: "23:00".into(), ..AiInfo::default() });

    // 一轮之后：假模型建两张卡、连线、嵌入白板。
    let chat = Arc::new(fake(Box::new(providers::Fake::demo_tagged(0))));
    let session = chat.new_session("神经网络怎么学习").expect("建会话");
    let mut done = ChatPane { ai: ai.clone(), ..ChatPane::default() };
    done.session = Some(kb_domain::Session { id: session, title: "神经网络怎么学习".into() });
    done.entries = vec![Entry::Day("今天 · 11月26日".into()), Entry::User(ASK.into()), Entry::Ai(ANSWER.into()), Entry::User("把这两个想法连起来".into())];
    let mut events = Vec::new();
    chat.run(session, None, "把这两个想法连起来", &AtomicBool::new(false), &mut |e| events.push(e));
    let pane_events = events;
    let snap = feed.load_full();

    // 同一个会话里前后两次嵌入：第一次之后再改白板，第二次嵌入的是新版。第一次那张预览要画旧版。
    let region = pane_events.iter().find_map(|e| if let kb_ai::SessionEvent::Canvas { canvas_id, .. } = e { Some(*canvas_id) } else { None }).expect("嵌入事件");
    let first = snap.rev;
    let moved = feed.load_full();
    let (inst, pos) = moved.instances.iter().find(|i| i.region == region).map(|i| (i.id, i.pos)).expect("区域里有卡");
    act(&engine, "move", json!({ "instance": inst, "pos": [pos[0] + 260.0, pos[1] + 140.0] }));
    let snap = feed.load_full();

    // 每日整理：放几张草稿，跑一次整理（没有密钥时用的假整理模型），"整理"会话进会话列表，打开能看到摘要。
    drafts(&engine, &["随手记一", "随手记二", "随手记三"]);
    let fake_organize = || Arc::from(providers::make("fake-organize", &settings, kb_ai::Task::Routine).expect("整理假模型"));
    kb_ai::organize(engine.clone(), fake_organize(), fake_organize(), &settings, &dir, &std::sync::atomic::AtomicBool::new(false)).expect("整理");
    let sessions = engine.store().sessions().expect("会话");
    let organized = sessions.iter().find(|s| s.title == kb_ai::SESSION_TITLE).cloned().expect("整理会话");
    let messages = engine.store().messages(organized.id).expect("消息");
    let after_organize = feed.load_full();

    // 流式中途用的假模型：一轮只吐半句话。
    let half = Arc::new(fake(Box::new(providers::Fake::new(vec![vec![providers::text("先看损失函数：它衡量预测和正确答案差多少，")]; SIZES.len()]))));

    // 一轮之后的聊天栏：存着的几条 + 这一轮的流式事件。
    let after_turn = || {
        let mut pane = ChatPane { ai: ai.clone(), session: done.session.clone(), entries: done.entries.clone(), inbox_count: Some(12), ..ChatPane::default() };
        for e in pane_events.iter().cloned() {
            pane.apply(e);
        }
        // 嵌入的是这一轮刚结束时的版本，白板之后又改过：预览要画旧版，旧版由命令层取回（窗口里是命令线程做同一件事）。
        let embedded = pane.entries.iter().find_map(|e| if let Entry::Canvas { rev, .. } = e { Some(*rev) } else { None }).expect("嵌入条目");
        pane.previews.loaded(region, embedded, crate::ops::canvas_at(&engine, region, embedded));
        pane
    };

    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut pane = after_turn();
        shoot(s, &snap, theme, size, &format!("chat-after-turn-{tag}"), &mut pane, &[]);

        // 嵌入历史：旧版（取回来的）和最新版并排；取回这一步和窗口里命令线程做的是同一件事（preview::past）。
        let mut hist = ChatPane { ai: ai.clone(), session: done.session.clone(), entries: vec![Entry::Ai("第一次整理后：".into()), Entry::Canvas { region, rev: first }, Entry::Ai("又改过之后：".into()), Entry::Canvas { region, rev: snap.rev }], ..ChatPane::default() };
        hist.previews.loaded(region, first, crate::ops::canvas_at(&engine, region, first));
        shoot(s, &snap, theme, size, &format!("embed-history-{tag}"), &mut hist, &[]);
        hist.latest.insert(1);
        shoot(s, &snap, theme, size, &format!("embed-history-now-{tag}"), &mut hist, &[]);

        let mut mid = ChatPane { ai: ai.clone(), session: pane.session.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        mid.entries.push(Entry::User("再讲讲损失函数".into()));
        // 只取第一个事件就画：后面的（Done）还在通道里，界面看起来正在流式。
        let turn = half.start(session, None, "再讲讲损失函数".into(), Default::default(), Arc::new(|| {}));
        mid.apply(turn.events.recv().expect("第一段文字"));
        mid.started(kb_domain::Session { id: session, title: String::new() }, turn, None);
        shoot(s, &snap, theme, size, &format!("chat-streaming-{tag}"), &mut mid, &[]);

        let mut nokey = ChatPane { ai: Arc::new(AiInfo { fake: false, ..(*ai).clone() }), status: Some(Status::NoKey), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-no-key-{tag}"), &mut nokey, &[]);

        let mut folded = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-folded-{tag}"), &mut folded, &[|p: &mut ChatPane| p.folded = true]);

        // 拖到最宽（[ui.chat_width] max）：消息、预览、输入框都跟着面板宽走。
        let mut wide = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), width: Some(theme.ui.chat_width.max), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-wide-{tag}"), &mut wide, &[]);

        picks_shots(s, &snap, theme, size, &tag, &ai, &after_turn, region);

        let ai_on = Arc::new(AiInfo { organize: "07:00".into(), ..(*ai).clone() });
        let mut list = ChatPane::default();
        list.opened(Some(organized.clone()), &messages, sessions.clone(), ai_on.clone());
        list.history = true;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-sessions-{tag}"), &mut list, &[]);
        list.history = false;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-summary-{tag}"), &mut list, &[]);
    }

    // 整窗：聊天栏 + 白板 + 工具条 + 面包屑，用一轮之后的快照。
    crate::full_shots::run(s, theme, &engine, &snap, &after_turn);
}

/// AI 演示的聊天栏部分（design/ai-demo.md）：选中的小片、发出去后那句话下面的小片、演示钮开着（含悬停的名字）、拖宽中途、拖过最窄（松手前写"收起"、松手后收起）。
/// 选中取假模型那一轮建的区域和里面的两张卡；拖宽用带指针的输入帧（先悬停、按下、再移到新位置）。
#[allow(clippy::too_many_arguments)]
fn picks_shots(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), tag: &str, ai: &Arc<AiInfo>, base: &dyn Fn() -> ChatPane, region: kb_domain::Id) {
    let (dpr, win) = (size.2 as f32, [size.0 as f32, size.1 as f32]);
    let cards: Vec<kb_domain::Id> = snap.instances.iter().filter(|i| i.region == region).map(|i| i.id).take(2).collect();
    let picks: Vec<kb_domain::Id> = cards.iter().copied().chain([region]).collect();
    let typed = |p: &mut ChatPane| p.draft = "把这几个讲一遍".into();
    // 输入框上方的小片 + 已打了一半的话。
    let mut sel = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    sel.set_selection(picks.iter().copied());
    shoot(s, snap, theme, size, &format!("chat-picks-{tag}"), &mut sel, &[typed]);
    // 点掉一枚（×）：少一枚。
    sel.dismissed.insert(picks[0]);
    shoot(s, snap, theme, size, &format!("chat-picks-removed-{tag}"), &mut sel, &[]);
    // 发出去后：那句话下面同样的小片（没有 ×），输入框上方清空。
    let mut sent = ChatPane { ai: ai.clone(), entries: vec![Entry::Day("今天 · 11月27日".into()), Entry::User("把这几个讲一遍".into()), Entry::Picks(picks.clone()), Entry::Ai("好，我开一块演示板，一步一步讲。".into())], ..ChatPane::default() };
    sent.set_selection(picks.iter().copied());
    sent.dismissed.extend(picks.iter().copied());
    shoot(s, snap, theme, size, &format!("chat-picks-sent-{tag}"), &mut sent, &[]);
    // 演示钮开着（输入框里发送钮左边亮着、星芒着紫），再把指针停在上面等名字签出来。
    let mut demo = ChatPane { ai: ai.clone(), demo: true, ..ChatPane::default() };
    demo.set_selection(picks.iter().copied());
    shoot(s, snap, theme, size, &format!("chat-demo-on-{tag}"), &mut demo, &[typed]);
    let star = demo_rect(theme, &demo, win, dpr);
    let over = Input { pointer: Some([(star[0] + star[2]) / 2.0, (star[1] + star[3]) / 2.0]), ..Input::default() };
    shoot_in(s, snap, theme, size, &format!("chat-demo-hover-{tag}"), &mut demo, &[], &[Input::default(), over.clone(), over.clone(), over]);
    // 拖宽：抓住右边缘往左拖一截（面板变窄，细轨、刻度、宽度签）；再拖过最窄（签写"收起"）；松手后收起。
    let grip = |p: &ChatPane| layers::chat_grip(theme, layers::chat_panel(theme, p.side(theme).unwrap_or(0.0), win, dpr), dpr);
    let mut drag = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    let g = grip(&drag);
    let (x0, y) = ((g[0] + g[2]) / 2.0, (g[1] + g[3]) / 2.0);
    let at = |x: f32, down: bool, pressed: bool, released: bool| Input { pointer: Some([x, y]), down, pressed, released, ..Input::default() };
    let width_x = |w: f32| layers::chat_panel(theme, 0.0, win, dpr)[0] + w * dpr;
    let mid = width_x(theme.ui.chat_width.min + 40.0);
    let past = width_x(theme.ui.chat_width.min - theme.ui.chat_width.fold - 20.0);
    let press = [Input::default(), at(x0, false, false, false), at(x0, true, true, false)];
    shoot_in(s, snap, theme, size, &format!("chat-drag-{tag}"), &mut drag, &[], &[press.as_slice(), &[at(mid, true, false, false)]].concat());
    let mut fold = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    shoot_in(s, snap, theme, size, &format!("chat-drag-fold-{tag}"), &mut fold, &[], &[press.as_slice(), &[at(past, true, false, false)]].concat());
    let mut gone = ChatPane { ai: ai.clone(), entries: base().entries, ..ChatPane::default() };
    shoot_in(s, snap, theme, size, &format!("chat-drag-collapsed-{tag}"), &mut gone, &[], &[press.as_slice(), &[at(past, true, false, false), at(past, false, false, true), Input::default(), Input::default()]].concat());
}

/// 演示钮在面板里的位置（物理像素）：输入框最下一行，发送钮左边（和 view.rs 同一套算法，只给截图悬停用）。
fn demo_rect(theme: &Theme, pane: &ChatPane, win: [f32; 2], dpr: f32) -> kb_scene::draw::Rect {
    let side = layers::chat_panel(theme, pane.side(theme).unwrap_or(0.0), win, dpr);
    let (pad, ih) = (theme.ui_style("chat", &[]).padding * dpr, theme.ui_style("chat_input", &[]).size[1] * dpr);
    let (send, star) = (theme.ui_style("chat_send", &[]).size.map(|v| v * dpr), theme.ui_style("chat_demo", &[]).size.map(|v| v * dpr));
    let inset = (ih - send[1]) / 2.0;
    let (right, bottom) = (side[2] - pad - inset - send[0] - inset, side[3] - pad - inset);
    let top = bottom - send[1] + (send[1] - star[1]) / 2.0;
    [right - star[0], top, right, top + star[1]]
}

/// 画一张：先静止一帧，依次做 steps 里的改动（每步一帧），最后等过渡走完再取一帧。
pub fn shoot(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), name: &str, pane: &mut ChatPane, steps: &[fn(&mut ChatPane)]) {
    shoot_in(s, snap, theme, size, name, pane, steps, &[]);
}

/// 同 `shoot`，第 k 帧用 inputs[k] 当输入（超出的帧是空输入）：指针悬停、按下拖动都靠它。帧数取两者里多的。
#[allow(clippy::too_many_arguments)]
pub fn shoot_in(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), name: &str, pane: &mut ChatPane, steps: &[fn(&mut ChatPane)], inputs: &[Input]) {
    // 取景按这张快照：演示库和聊天用的临时库不是同一份，按 s.snap 取景白板会对着没有卡的地方。
    let view = s.view_of(snap, size, 0.8);
    let dpr = size.2 as f32;
    let win = [size.0 as f32, size.1 as f32];
    let base = Shooter::stage(view).draw(snap, theme, &plain(None), None, 0.0).list;
    let mut items = Vec::new();
    let idle = Input::default();
    let frames = (2 + steps.len()).max(inputs.len());
    let mut st = kb_ui::UiState::default();
    for k in 0..frames {
        if k >= 1 && k <= steps.len() {
            steps[k - 1](pane);
        }
        // 嵌入的白板预览和标题匹配规则都在后台线程里算：等它们到了再补一帧，否则预览是空的、链接没画出来
        // （点开第 0 个链接时规则还是空的）。窗口里是每帧收一次，这里等到没有在算的为止。
        loop {
            let mut ui = Ui::new(theme, &mut st, inputs.get(k).unwrap_or(&idle), dpr, k as f64 * 2.0);
            pane.frame(&mut ui, snap, theme, win, dpr);
            items = ui.finish().list.items;
            if !pane.links.busy() && !pane.previews.busy() {
                break;
            }
            while pane.links.busy() || pane.previews.busy() {
                std::thread::sleep(std::time::Duration::from_millis(2));
                pane.links.sync(snap);
                pane.previews.poll();
            }
        }
    }
    let mut list = DrawList { background: base.background, items: base.items };
    list.items.extend(items);
    s.save(name, &list, [size.0, size.1]);
}
