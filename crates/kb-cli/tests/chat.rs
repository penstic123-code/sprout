//! AI 后端集成测试：假模型跑一轮“建两张卡、放到白板、连一条线、embed”。
//! 检查卡片和关系写进库、操作的 actor 是 ai 且带会话 id、embed 在消息里留下白板引用、AI 的每一步都能撤销。
//! 放在 kb-cli 里是因为只有这里同时接着 kb-ai、命令层和存储。

use std::sync::{atomic::AtomicBool, Arc};

mod common;

use kb_ai::{providers::{call, text, Fake}, Chat, ModelError, ModelEvent, ModelProvider, Settings, Status, Stop, TurnRequest};
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Block, Change, RelationKind, Role, Status as NodeStatus};
use kb_store::Vault;
use serde_json::json;

#[test]
fn ai_turn_builds_cards_and_every_step_undoes() {
    let dir = common::temp("chat");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let script = vec![
        vec![
            text("建两张卡。"),
            call("t1", "create", json!({ "title": "甲", "body": "第一张" })),
            call("t2", "create", json!({ "title": "乙", "body": "第二张" })),
            call("t3", "place", json!({ "node": "甲", "region": "板", "pos": [0.0, 0.0] })),
            call("t4", "place", json!({ "node": "乙", "region": "板", "pos": [200.0, 0.0] })),
            call("t5", "connect", json!({ "from": "乙", "to": "甲", "type": "supports" })),
            call("t6", "embed", json!({ "canvas_id": "板" })),
        ],
        vec![text("好了。")],
    ];
    let settings = Settings::load(Some(&dir)).unwrap();
    let chat = Chat::new(engine.clone(), Arc::new(Fake::new(script)), &settings).unwrap();
    let session = chat.new_session("测试").unwrap();
    let status = chat.run(session, None, "帮我建两张卡", &AtomicBool::new(false), &mut |_| {});
    assert_eq!(status, Status::Finished);

    // 卡片、关系、实例都写进了库；AI 新建的卡是草稿。
    let snap = engine.store().snapshot();
    assert_eq!(snap.nodes.len(), 2);
    assert!(snap.nodes.values().all(|n| n.status == NodeStatus::Draft));
    assert!(snap.relations.iter().any(|r| r.kind == RelationKind::Semantic("supports".into())));
    assert_eq!(snap.instances.len(), 2);

    // 改了卡片、实例、区域的操作全部 actor = ai 并带会话 id；会话和用户那句话是 user。
    let ops = engine.store().ops_after(0).unwrap();
    let edits: Vec<_> = ops.iter().filter(|o| o.op.changes.iter().any(|c| !matches!(c, Change::Session { .. } | Change::Message { .. }))).collect();
    assert_eq!(edits.len(), 5);
    assert!(edits.iter().all(|o| o.op.actor == Actor::Ai && o.op.session.as_deref() == Some(&session.to_string())));
    assert!(ops.iter().filter(|o| o.op.actor == Actor::User).count() >= 2);

    // embed 在助手消息里留下白板引用；工具结果回给了模型。
    let msgs = engine.store().messages(session).unwrap();
    let canvas = msgs.iter().flat_map(|m| &m.blocks).find_map(|b| if let Block::CanvasRef { canvas_id, .. } = b { Some(*canvas_id) } else { None }).unwrap();
    assert_eq!(snap.regions[&canvas].name, "板");
    assert!(msgs.iter().flat_map(|m| &m.blocks).filter(|b| matches!(b, Block::ToolResult { is_error: false, .. })).count() == 6);

    // 每一步都能撤销：倒着一个个撤，回到空白。
    let ctx = Ctx::new(Actor::User);
    for o in edits.iter().rev() {
        engine.exec("undo", json!({ "op": o.op.id }), &ctx).unwrap();
    }
    let snap = engine.store().snapshot();
    assert!(snap.nodes.is_empty() && snap.instances.is_empty() && snap.regions.is_empty());
    drop((chat, engine));
    common::remove(dir);
}

/// 记下每次请求的系统提示和历史，再交给假模型。
struct Rec {
    inner: Fake,
    seen: std::sync::Mutex<Vec<(String, Vec<(Role, Vec<Block>)>)>>,
}

impl ModelProvider for Rec {
    fn name(&self) -> &str {
        "fake"
    }

    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        self.seen.lock().unwrap().push((req.system.clone(), req.history.clone()));
        self.inner.stream(req, cancel, emit)
    }
}

fn think(sig: &str) -> ModelEvent {
    ModelEvent::Block(Block::Thinking { raw: json!({ "type": "thinking", "thinking": "", "signature": sig }).to_string() })
}

/// 请求的前缀只往后长（design/tokens.md 第 1 节）：提示缓存按前缀命中，保留思考的签名也绑着前缀。
/// 检查：system 不变；每次请求的历史以上一次的开头；白板概要只在用户发话时附，第一次完整、之后只发变化、没变化不附；
/// 滑动窗口挪过之后，本轮之前的思考块全部去掉、本轮的照常回传。
#[test]
fn request_prefix_only_grows() {
    let dir = common::temp("chat_prefix");
    let engine = Arc::new(Engine::new(Arc::new(Vault::open(&dir).unwrap()), kb_command::Settings::load(None).unwrap()));
    let titles = ["甲", "乙", "丙", "丁"];
    let mut first: Vec<ModelEvent> = vec![think("s1")];
    for (i, t) in titles.iter().enumerate() {
        first.push(call(&format!("c{i}"), "create", json!({ "title": t, "body": "卡" })));
        first.push(call(&format!("p{i}"), "place", json!({ "node": t, "region": "板", "pos": [i as f64 * 200.0, 0.0] })));
    }
    let script = vec![
        first,
        vec![think("s2"), text("建好了。")],
        vec![text("看到了。")],
        vec![think("s3"), call("c9", "create", json!({ "title": "戊", "body": "卡" })), call("p9", "place", json!({ "node": "戊", "region": "板", "pos": [0.0, 300.0] }))],
        vec![text("加了一张。")],
        vec![think("s6"), text("看到变化了。")],
        vec![think("s4"), call("c10", "create", json!({ "title": "己", "body": "不摆" }))],
        vec![think("s5"), text("好。")],
    ];
    let rec = Arc::new(Rec { inner: Fake::new(script), seen: Default::default() });
    let settings = Settings::load(Some(&dir)).unwrap();
    let chat = Chat::with(engine.clone(), rec.clone(), settings.ai.clone(), "静态提示", kb_ai::Task::Chat).unwrap();
    let session = chat.new_session("前缀").unwrap();
    let no = AtomicBool::new(false);
    assert_eq!(chat.run(session, None, "建四张卡", &no, &mut |_| {}), Status::Finished);
    let board = engine.store().snapshot().region_named("板").unwrap().id;
    for say in ["看看白板", "再加一张", "现在呢"] {
        assert_eq!(chat.run(session, Some(board), say, &no, &mut |_| {}), Status::Finished);
    }
    let seen = rec.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 6);
    assert!(seen.iter().all(|(system, _)| system == "静态提示"));
    for w in seen.windows(2) {
        assert_eq!(w[1].1[..w[0].1.len()], w[0].1[..], "前缀变了");
    }
    // 每句用户发话附的概要：没有白板时完整的；换到"板"完整的；没变化不附；加了一张只发变化。
    let msgs = engine.store().messages(session).unwrap();
    let context: Vec<Option<String>> = msgs.iter().filter(|m| m.role == Role::User && m.blocks.iter().any(|b| matches!(b, Block::Text { .. }))).map(|m| m.blocks.iter().find_map(|b| if let Block::Context { text } = b { Some(text.clone()) } else { None })).collect();
    let head = |c: &Option<String>| c.as_deref().and_then(|t| t.lines().next()).map(String::from);
    assert_eq!(context.iter().map(head).collect::<Vec<_>>(), [Some("白板（完整）".into()), Some("白板（完整）".into()), None, Some("白板变化".into())]);
    assert!(context[3].as_deref().unwrap().contains("+ - ") && context[3].as_deref().unwrap().contains("「戊」"));

    // 窗口只留最近 4 条：挪过以后本轮之前的思考块去掉，本轮第一步的思考块在第二次请求里原样带回。
    let mut ai = settings.ai.clone();
    ai.history_messages = 4;
    let short = Chat::with(engine.clone(), rec.clone(), ai, "静态提示", kb_ai::Task::Chat).unwrap();
    assert_eq!(short.run(session, Some(board), "建一张不摆的", &no, &mut |_| {}), Status::Finished);
    let seen = rec.seen.lock().unwrap().clone();
    let (a, b) = (&seen[6].1, &seen[7].1);
    assert_eq!(b[..a.len()], a[..]);
    let prompt = b.iter().rposition(|(r, bs)| *r == Role::User && !bs.iter().any(|x| matches!(x, Block::ToolResult { .. }))).unwrap();
    assert!(prompt > 0 && b[..prompt].iter().flat_map(|(_, bs)| bs).all(|x| !matches!(x, Block::Thinking { .. })));
    assert!(b[prompt..].iter().flat_map(|(_, bs)| bs).any(|x| matches!(x, Block::Thinking { raw } if raw.contains("s4"))));
    drop((chat, short, engine));
    common::remove(dir);
}
