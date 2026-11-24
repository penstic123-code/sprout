//! 聊天栏的离屏截图（shots.rs 调用）：真的跑一轮假模型（走 kb-ai 的会话循环、命令层、写库），
//! 再把白板 + 聊天栏画成 PNG。四种样子 × 两种窗口：一轮之后、流式中途、没有密钥（设置面板开着）、侧栏收起。
//! 会往知识库里写会话和卡片，所以每次在系统临时目录里新开一个演示知识库跑，不碰打开的那个知识库。

use std::sync::{Arc, atomic::AtomicBool};

use kb_ai::{Chat, ModelProvider, Settings, Status, providers};
use kb_domain::Snapshot;
use kb_scene::{Board, DrawList};
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    ai::AiInfo,
    chat::{ChatPane, Entry},
    shots::{SIZES, Shooter, plain},
};

/// 一轮之前先放进去的两条（只显示，不发给模型）：看 Markdown 排版。
const ASK: &str = "神经网络怎么学习？";
const ANSWER: &str = "可以把它看成**反复试错**，有两个关键环节：\n- 前向传播：一层层往后算，得到预测\n- 反向传播：用 `loss` 倒推每个参数该往哪边调\n\n我把它们记到白板上。";

pub fn run(s: &mut Shooter, theme: &Theme) {
    let dir = std::env::temp_dir().join("kb-chat-shots");
    let _ = std::fs::remove_dir_all(&dir);
    let (vault, engine) = crate::vault::open(&dir);
    let feed = vault.feed();
    let settings = Settings::load(None).expect("默认设置");
    let fake = |p: Box<dyn ModelProvider>| Chat::new(engine.clone(), Arc::from(p), &settings).expect("会话循环");
    let ai = AiInfo { model: settings.claude.model.clone(), choices: settings.claude.choices.clone(), fake: true, ..AiInfo::default() };

    // 一轮之后：假模型建两张卡、连线、嵌入白板。
    let chat = Arc::new(fake(providers::make("fake", &settings).expect("假模型")));
    let session = chat.new_session("神经网络怎么学习").expect("建会话");
    let mut done = ChatPane { ai: ai.clone(), ..ChatPane::default() };
    done.session = Some(kb_domain::Session { id: session, title: "神经网络怎么学习".into() });
    done.entries = vec![Entry::User(ASK.into()), Entry::Ai(ANSWER.into()), Entry::User("把这两个想法连起来".into())];
    let mut events = Vec::new();
    chat.run(session, None, "把这两个想法连起来", &AtomicBool::new(false), &mut |e| events.push(e));
    let pane_events = events;
    let snap = feed.load_full();

    // 每日整理：放几张草稿，跑一次整理（没有密钥时用的假整理模型），"整理"会话进会话列表，打开能看到摘要。
    crate::demo::drafts(&engine, &["随手记一", "随手记二", "随手记三"]);
    kb_ai::organize(engine.clone(), Arc::from(providers::make("fake-organize", &settings).expect("整理假模型")), &settings).expect("整理");
    let sessions = engine.store().sessions().expect("会话");
    let organized = sessions.iter().find(|s| s.title == kb_ai::SESSION_TITLE).cloned().expect("整理会话");
    let messages = engine.store().messages(organized.id).expect("消息");
    let after_organize = feed.load_full();

    // 流式中途用的假模型：一轮只吐半句话。
    let half = Arc::new(fake(Box::new(providers::Fake::new(vec![vec![providers::text("先看损失函数：它衡量预测和正确答案差多少，")]; SIZES.len()]))));

    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let mut pane = ChatPane { ai: ai.clone(), session: done.session.clone(), entries: done.entries.clone(), ..ChatPane::default() };
        for e in pane_events.iter().cloned() {
            pane.apply(e);
        }
        shoot(s, &snap, theme, size, &format!("chat-after-turn-{tag}"), &mut pane, &[]);

        let mut mid = ChatPane { ai: ai.clone(), session: pane.session.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        mid.entries.push(Entry::User("再讲讲损失函数".into()));
        // 只取第一个事件就画：后面的（Done）还在通道里，界面看起来正在流式。
        let turn = half.start(session, None, "再讲讲损失函数".into(), Arc::new(|| {}));
        mid.apply(turn.events.recv().expect("第一段文字"));
        mid.started(kb_domain::Session { id: session, title: String::new() }, turn, None);
        shoot(s, &snap, theme, size, &format!("chat-streaming-{tag}"), &mut mid, &[]);

        let mut nokey = ChatPane { ai: AiInfo { fake: false, ..ai.clone() }, status: Some(Status::NoKey), settings: true, ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-no-key-{tag}"), &mut nokey, &[]);

        let mut folded = ChatPane { ai: ai.clone(), entries: pane.entries.clone(), ..ChatPane::default() };
        shoot(s, &snap, theme, size, &format!("chat-folded-{tag}"), &mut folded, &[|p: &mut ChatPane| p.folded = true]);

        let ai_on = AiInfo { organize: "07:00".into(), ..ai.clone() };
        let mut list = ChatPane::default();
        list.opened(Some(organized.clone()), &messages, sessions.clone(), ai_on.clone());
        list.history = true;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-sessions-{tag}"), &mut list, &[]);
        list.history = false;
        shoot(s, &after_organize, theme, size, &format!("chat-organize-summary-{tag}"), &mut list, &[]);
        list.settings = true;
        shoot(s, &after_organize, theme, size, &format!("chat-settings-organize-{tag}"), &mut list, &[]);
    }
}

/// 画一张：先静止一帧，依次做 steps 里的改动（每步一帧），最后等过渡走完再取一帧。
fn shoot(s: &mut Shooter, snap: &Snapshot, theme: &Theme, size: (u32, u32, f64), name: &str, pane: &mut ChatPane, steps: &[fn(&mut ChatPane)]) {
    let view = s.view(size, 0.8);
    let dpr = size.2 as f32;
    let win = [size.0 as f32, size.1 as f32];
    let mut board = Board::new(theme, view.zoom);
    let base = board.frame(snap, &view, theme, &plain(None), 0.0).list;
    let mut items = Vec::new();
    let input = Input::default();
    let frames = 2 + steps.len();
    for k in 0..frames {
        if k >= 1 && k <= steps.len() {
            steps[k - 1](pane);
        }
        let mut st = std::mem::take(&mut pane.ui);
        let mut ui = Ui::new(theme, &mut st, &input, dpr, k as f64 * 2.0);
        pane.frame(&mut ui, snap, theme, win, dpr);
        items = ui.finish().list.items;
        pane.ui = st;
    }
    let mut list = DrawList { background: base.background, items: base.items };
    list.items.extend(items);
    s.save(name, &list, [size.0, size.1]);
}
