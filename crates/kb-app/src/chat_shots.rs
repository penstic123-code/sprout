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
    let (vault, engine) = crate::vault::open(&dir, true).expect("打开临时库");
    let feed = vault.feed();
    let settings = Settings::load(None).expect("默认设置");
    let fake = |p: Box<dyn ModelProvider>| Chat::new(engine.clone(), Arc::from(p), Arc::new(providers::Fake::new(vec![])), &settings).expect("会话循环");
    let ai = Arc::new(AiInfo { organize: "23:00".into(), ..AiInfo::of(&settings, kb_ai::Conns::default()) });

    // 一轮之后：假模型建两张卡、连线、嵌入白板。
    let chat = Arc::new(fake(Box::new(providers::Fake::demo_tagged(0))));
    let session = chat.new_session("神经网络怎么学习").expect("建会话");
    let mut done = ChatPane { ai: ai.clone(), ..ChatPane::default() };
    done.session = Some(kb_domain::Session { id: session, title: "神经网络怎么学习".into() });
    done.entries = vec![Entry::Day("今天 · 11月26日".into()), Entry::User(ASK.into()), Entry::Ai(ANSWER.into()), Entry::User("把这两个想法连起来".into())];
    let mut events = Vec::new();
    chat.run(session, "把这两个想法连起来", &AtomicBool::new(false), &mut |e| events.push(e));
    let pane_events = events;
    let snap = feed.load_full();

    // 同一个会话里前后两次嵌入：第一次之后再改白板，第二次嵌入的是新版。第一次那张预览要画旧版。
    let region = pane_events.iter().find_map(|e| if let kb_ai::SessionEvent::Canvas { canvas_id, .. } = e { Some(*canvas_id) } else { None }).expect("嵌入事件");
    let first = snap.rev;
    let moved = feed.load_full();
    let (inst, pos) = moved.instances.iter().find(|i| i.region == region).map(|i| (i.id, i.pos)).expect("区域里有卡");
    act(&engine, "move", json!({ "instance": inst, "pos": [pos[0] + 260.0, pos[1] + 140.0] }));
    // AI 演示：另一个会话里跑一轮带 demo_step 的假模型（aidemo_shots.rs），演示条和步骤片用它的事件。
    let demo = crate::aidemo_shots::turn(&engine, &settings, region);
    let snap = feed.load_full();
    let after_demo = snap.clone();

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

        // 内容比面板高、指针停在面板右缘附近：滚动条该露出来、贴着面板边。
        let mut tall = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        tall.entries.extend([Entry::User(ASK.into()), Entry::Ai(ANSWER.into())].iter().cycle().take(12).cloned());
        let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
        let panel = crate::layers::chat_panel(theme, tall.side(theme, win[0] / d).unwrap_or(0.0), win, d);
        let near = Input { pointer: Some([panel[2] - 4.0 * d, (panel[1] + panel[3]) / 2.0]), ..Input::default() };
        shoot_in(s, &snap, theme, size, &format!("chat-scrollbar-{tag}"), &mut tall, &[], &[near.clone(), near.clone(), near.clone(), near]);

        let mut mid = ChatPane { ai: ai.clone(), session: pane.session.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        mid.entries.push(Entry::User("再讲讲损失函数".into()));
        // 只取第一个事件就画：后面的（Done）还在通道里，界面看起来正在流式。
        let turn = half.start(session, "再讲讲损失函数".into(), Default::default(), Arc::new(|| {}));
        mid.apply(turn.events.recv().expect("第一段文字"));
        mid.started(kb_domain::Session { id: session, title: String::new() }, turn);
        shoot(s, &snap, theme, size, &format!("chat-streaming-{tag}"), &mut mid, &[]);

        let mut nokey = ChatPane { ai: Arc::new((*ai).clone()), status: Some(Status::NoKey), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-no-key-{tag}"), &mut nokey, &[]);

        let mut folded = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-folded-{tag}"), &mut folded, &[|p: &mut ChatPane| p.folded = true]);

        // 拖到最宽（[ui.chat_width] max）：消息、预览、输入框都跟着面板宽走。
        let mut wide = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), width: Some(theme.ui.chat_width.max), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-wide-{tag}"), &mut wide, &[]);

        // 悬停在 AI 回复右下角：出「存上白板」圆钮与悬停签；以及最窄宽度（220px）选取模式三按钮条。
        let mut hover_pane = ChatPane { ai: ai.clone(), session: done.session.clone(), entries: vec![Entry::User(ASK.into()), Entry::Ai(ANSWER.into())], ..ChatPane::default() };
        let h_panel = crate::layers::chat_panel(theme, hover_pane.side(theme, win[0] / d).unwrap_or(0.0), win, d);
        let pad = theme.ui_style("chat", &[]).padding * d;
        let head_h = theme.ui_style("chat_head", &[]).size[1] * d;
        let scroll_w = theme.ui_style("scroll", &[]).size[0] * d;
        let bubble = theme.ui_style("chat_bubble", &[]);
        let txt_s = theme.ui_style("chat_text", &[]);
        let keep_sz = theme.ui_style("chat_keep", &[]).size.map(|v| v * d);
        let right = h_panel[2] - pad - 2.0 * scroll_w;
        let list_top = h_panel[1] + pad + head_h;
        let user_h = (2.0 * bubble.padding + bubble.body.size * bubble.body.line_height) * d;
        let ai_top = list_top + user_h + txt_s.size[1] * d;
        let ai_h = (7.0 * txt_s.body.size * txt_s.body.line_height + 3.0 * txt_s.padding) * d;
        let on_keep = Input { pointer: Some([right - keep_sz[0] / 2.0, ai_top + ai_h - keep_sz[1] / 2.0]), ..Input::default() };
        shoot_in(s, &snap, theme, size, &format!("chat-hover-keep-{tag}"), &mut hover_pane, &[], &[on_keep.clone(), on_keep.clone(), on_keep.clone()]);
        drag_answer(s, &snap, theme, size, &mut hover_pane, on_keep);

        let mut pick_min = ChatPane { ai: ai.clone(), session: done.session.clone(), entries: vec![Entry::User(ASK.into()), Entry::Ai(ANSWER.into())], width: Some(theme.ui.chat_width.min), picking: true, ..ChatPane::default() };
        pick_min.picked.insert(0);
        shoot(s, &snap, theme, size, &format!("chat-pick-min-{tag}"), &mut pick_min, &[]);

        crate::aidemo_shots::chat(s, &snap, theme, size, &tag, &ai, &after_turn, region, demo.as_ref());

        let ai_on = Arc::new(AiInfo { organize: "07:00".into(), ..(*ai).clone() });
        let mut list = ChatPane::default();
        list.opened(Some(organized.clone()), &messages, sessions.clone(), ai_on.clone());
        list.history = true;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-sessions-{tag}"), &mut list, &[]);
        list.history = false;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-summary-{tag}"), &mut list, &[]);
        // 结果小卡展开：列出动过的卡；撤销过的小卡图标灰着。
        let result = messages.iter().find(|m| m.blocks.iter().any(|b| matches!(b, kb_domain::Block::Organized { .. }))).map(|m| m.id).expect("整理留下结果小卡");
        list.result_open.insert(result);
        shoot(s, &after_organize, theme, size, &format!("chat-organize-result-{tag}"), &mut list, &[]);
        list.reverted.insert(result);
        shoot(s, &after_organize, theme, size, &format!("chat-organize-result-undone-{tag}"), &mut list, &[]);
        list.result_open.clear();
        list.reverted.clear();

        // 顶栏整理钮三种样子（chat/organize.rs）：空闲的星芒、在跑（小面板开着：第几步、做了什么、停止）、跑完的对勾（点开看结果）。
        use crate::organize_event::{Event, Summary};
        let mut idle = ChatPane { ai: ai_on.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-organize-btn-idle-{tag}"), &mut idle, &[]);
        let mut running = ChatPane { ai: ai_on.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        for e in [Event::Step(kb_ai::OrganizeStep::Connect), Event::Did(kb_ai::Act::Confirm), Event::Did(kb_ai::Act::Confirm), Event::Did(kb_ai::Act::Link), Event::Did(kb_ai::Act::Link), Event::Did(kb_ai::Act::Link), Event::Step(kb_ai::OrganizeStep::Tidy), Event::Did(kb_ai::Act::Propose)] {
            running.organize.event(e);
        }
        running.organize.open = true;
        shoot(s, &snap, theme, size, &format!("chat-organize-btn-running-{tag}"), &mut running, &[]);
        let summary = Summary { added: 2, linked: 5, held: 2, added_card: Some(kb_domain::Id(1)), linked_card: Some(kb_domain::Id(1)) };
        let mut finished = ChatPane { ai: ai_on.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        finished.organize.event(Event::Done(Ok(summary)));
        shoot(s, &snap, theme, size, &format!("chat-organize-btn-done-{tag}"), &mut finished, &[]);
        finished.organize.open = true;
        shoot(s, &snap, theme, size, &format!("chat-organize-btn-done-open-{tag}"), &mut finished, &[]);
        finished.organize.event(Event::Done(Err("没有密钥".into())));
        shoot(s, &snap, theme, size, &format!("chat-organize-btn-failed-{tag}"), &mut finished, &[]);
    }

    // AI 出的待收闪卡（propose_card）：一组三张，其中一张收下了；另一组只有一张。状态来自快照（笔记的 flashcard 字段），所以直接在库里写。
    let asks = ["〜ずに 和 〜ないで 的区别", "置身事内：地方政府的债务从哪来", "下面哪些是意符？"];
    let ids: Vec<String> = asks.iter().map(|q| act(&engine, "propose_card", json!({ "question": q, "answer": "答案" }))["id"].as_str().expect("新卡 id").to_string()).collect();
    let lone = act(&engine, "propose_card", json!({ "question": "反向传播在算什么", "answer": "每个参数对损失的影响" }));
    assert!(lone["id"].is_string());
    let proposed = feed.load_full();
    act(&engine, "accept_card", json!({ "node": ids[1] }));
    let one_accepted = feed.load_full();
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut pane = ChatPane { ai: ai.clone(), entries: vec![Entry::User("出几张卡".into()), Entry::Ai("出了三张，你看看要不要。".into()), Entry::Suggest(ids.iter().map(|s| crate::chat::Suggestion::Card(s.parse().unwrap())).collect()), Entry::Ai("再补一张：".into()), Entry::Suggest(vec![crate::chat::Suggestion::Card(lone["id"].as_str().unwrap().parse().unwrap())])], ..ChatPane::default() };
        shoot(s, &proposed, theme, size, &format!("chat-suggest-{tag}"), &mut pane, &[]);
        shoot(s, &one_accepted, theme, size, &format!("chat-suggest-one-accepted-{tag}"), &mut pane, &[]);
    }

    // 整窗：聊天栏 + 白板 + 工具条 + 面包屑，用一轮之后的快照。
    crate::full_shots::run(s, theme, &engine, &snap, &after_turn);
    // AI 演示的白板这边（会往库里再写：主白板上的一轮、保留演示板），所以放在最后。
    if let Some(d) = &demo {
        crate::aidemo_board_shots::run(s, theme, &engine, &settings, &ai, d, &after_demo);
    }

    // 未上板的卡只有 node id。先经过真实对话输入框，再让本地假模型跑一轮，核对送进 Picks 的正文。
    let body = "这段摘录只存在收集盒里";
    let node = act(&engine, "create", json!({ "title": "阅读摘录", "body": body }));
    let node: kb_domain::Id = node["id"].as_str().unwrap().parse().unwrap();
    let turn = fake(Box::new(providers::Fake::new(vec![vec![providers::text("收到")]])));
    let sid = turn.new_session("引用检查").unwrap();
    let mut draft = ChatPane { draft: "解释这张卡".into(), ..ChatPane::startup() };
    draft.attach_cards([node, node]);
    let mut st = kb_ui::UiState::default();
    let (_, out) = crate::layers::run_bare(theme, &mut st, &Input::default(), 1.0, 0.0, true, |ui| {
        draft.frame(ui, &feed.load_full(), theme, [1280.0, 800.0], 1.0)
    });
    assert_eq!(draft.shown, vec![node]);
    assert!(draft.handle(&out, false, [0.0; 4]).is_empty(), "附着不能触发发送");
    let sent = draft.handle(&out, true, [0.0; 4]);
    let [crate::chat::Intent::Send(crate::ops::Request::Say { text, picks, .. })] = sent.as_slice() else { panic!("主动发送一次") };
    assert_eq!(picks.ids, vec![node]);
    turn.run_with(sid, text, picks, &AtomicBool::new(false), &mut |_| {});
    let history = engine.store().messages(sid).unwrap();
    let seen = history.iter().flat_map(|m| &m.blocks).filter_map(|b| match b {
        kb_domain::Block::Picks { ids, text } if ids == &[node] => Some(text.matches(body).count()),
        _ => None,
    }).sum::<usize>();
    assert_eq!(seen, 1, "模型应收到未上板的卡片正文，且只有一份");
}

/// 真实按钮按下后拖到导航。松手只能生成一条 Keep，不能顺带按了原按钮或切到闪卡页。
fn drag_answer(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), pane: &mut ChatPane, start: Input) {
    use crate::{chat::Intent, cross_drop::{self, Source, Target}, layers, ops::Request, page::{Nav, Opens}};
    let dpr = size.2 as f32;
    let win = [size.0 as f32, size.1 as f32];
    let mut st = kb_ui::UiState::default();
    let mut nav = Nav::new();
    let mut point = start.pointer;
    for k in 0..8 {
        let input = Input { pointer: point, pressed: k == 3, down: (3..7).contains(&k), released: k == 7, ..Default::default() };
        nav.zones.source = pane.carry_answer(&input, theme, dpr).then_some(Source::Answer);
        let pass = layers::Pass { theme, input: &input, dpr, now: k as f64, reduced: false, win, search: None, zen: false, peek: false };
        let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| ui.layer(layers::CHAT, |ui| pane.frame(ui, snap, theme, win, dpr)));
        let placed = pane.answer_drop(&out.events, &input);
        assert!(nav.clicked(&out.events).is_none());
        assert!(!pane.handle(&out, false, [0.0; 4]).iter().any(|i| matches!(i, Intent::Send(Request::Keep(_)))));
        if k == 3 { point = Some(kb_ui::geom::centre(nav.rect_of(Opens::Cards).unwrap())); }
        if k == 6 {
            assert_eq!(nav.zones.source, Some(Source::Answer), "没有按中保存回答的按钮 {size:?}");
            let mut list = Shooter::stage(s.view_of(snap, size, 0.8)).draw(snap, theme, &plain(None), 0.0).list;
            list.items.extend(out.list.items);
            s.save(&format!("chat-drop-flash-{}", crate::shots::tag(size)), &list, [size.0, size.1]);
        }
        if k == 7 {
            let (reply, p) = placed.unwrap();
            assert_eq!(cross_drop::target(&nav, Source::Answer, p), Some(Target::Flash));
            let Some(Request::Keep(args)) = reply.request(Target::Flash, None) else { panic!("制卡") };
            assert_eq!(args["turns"][0]["title"], ASK);
            assert_eq!(args["turns"][0]["answer"], ANSWER);
            assert!(args["session"].is_string() && args["flashcard"] == true);
        }
    }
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
    let base = Shooter::stage(view).draw(snap, theme, &plain(None), 0.0).list;
    let mut items = Vec::new();
    let idle = Input::default();
    let frames = (2 + steps.len()).max(inputs.len());
    let mut st = kb_ui::UiState::default();
    // 窗口里规则来自白板的缓存；截图没有白板，现算一份（同一个 TitleLinks::refresh）。
    pane.links.adopt(&kb_domain::TitleLinks::refresh(snap.nodes.values(), &crate::settings::default_link(), None));
    for k in 0..frames {
        if k >= 1 && k <= steps.len() {
            steps[k - 1](pane);
        }
        // 嵌入的白板预览在后台线程里算：等它到了再补一帧，否则预览是空的。窗口里是每帧收一次，这里等到没有在算的为止。
        loop {
            let mut ui = Ui::new(theme, &mut st, inputs.get(k).unwrap_or(&idle), dpr, k as f64 * 2.0);
            pane.frame(&mut ui, snap, theme, win, dpr);
            let out = ui.finish();
            // 点了什么照窗口里一样处理（星芒菜单靠它开、选）；白板上的事（飞过去、打开板）截图里不做。
            _ = pane.handle(&out, false, [0.0; 4]);
            items = out.list.items;
            if !pane.previews.busy() {
                break;
            }
            while pane.previews.busy() {
                std::thread::sleep(std::time::Duration::from_millis(2));
                pane.previews.poll();
            }
        }
    }
    let mut list = DrawList { background: base.background, items: base.items };
    list.items.extend(items);
    s.save(name, &list, [size.0, size.1]);
}
