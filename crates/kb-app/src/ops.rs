//! 界面发出的写入：一个命令线程执行（UI 线程不写盘、不等写入，architecture.md 第 3 节）。
//! 用户在画布上的每个动作都翻译成命令层的命令（和 CLI、AI 走同一条路），由 kb-store 的写入线程落盘；
//! 结果经快照回来：每个请求做完都回一个 `Reply`，此时快照已经发布，界面据此丢掉乐观的临时状态。
//! 撤销 / 重做的历史也在这个线程里，按"一次动作"为单位；AI 的一整轮（`Record`）也作为一组记进来。
//! 聊天的读写（读历史、建会话、存密钥、换模型）也在这里做，界面线程不碰磁盘；AI 怎么接在 ai.rs。

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}, thread};

use kb_ai::TurnHandle;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Message, Session, Snapshot};
use serde_json::{json, Value};

use crate::ai::{Ai, AiInfo};

/// 新建卡片的标题；用户马上会改，留空的话命令层不接受。
const NEW_TITLE: &str = "新卡片";

pub enum Request {
    /// 把这些实例各平移 delta（世界单位），一次操作。
    Shift(Vec<Id>, [f64; 2]),
    /// 在世界位置建一张卡。
    Create([f64; 2]),
    /// 保存编辑：只带真的变了的字段。
    Patch { node: Id, title: Option<String>, body: Option<String> },
    Undo,
    Redo,
    /// AI 一轮改白板的操作 id：记成一次动作，Ctrl+Z 一下撤掉整轮。
    Record(Vec<String>),
    /// 读会话和它的消息（None = 最近一个；打开程序时发这个，同时准备好 AI）。
    Open(Option<Id>),
    /// 发一句话；session 为 None（新对话）时先建会话，标题取这句话的开头。
    Say { session: Option<Id>, canvas: Option<Id>, text: String },
    /// 存 / 清 API 密钥（Windows 凭据管理器），换模型（写进知识库的 settings.toml）；之后 AI 按新设置重建。
    SetKey(String),
    ClearKey,
    SetModel(String),
    /// 每日整理的时刻（"HH:MM"，空 = 关），写进知识库的 settings.toml。
    SetOrganize(String),
    /// 定时器跑完一次整理（organize_timer.rs）：整轮改动记成一次动作，聊天栏刷新会话列表。
    Organized(Vec<String>),
    /// 搜索（混合检索，只读）：结果回 Found。
    Search(String),
    /// 整理布局（力导向）：这块区域的卡按关系重新排，pinned 的不动。按此刻的快照算，带着它的版本号提交，
    /// 期间库被改过就整次作废（命令层的版本检查），不覆盖别人的改动。
    Arrange { region: Id, pinned: Vec<Id>, spacing: f64 },
    /// 取嵌入白板在那个版本时的样子（预览卡用，只读，走命令层的回放缓存）：结果回 Canvas。
    Canvas { region: Id, rev: u64 },
    /// 取聊天里进度卡在那个版本时的组件（只读，走回放缓存）：结果回 Component。
    Component { id: Id, rev: u64 },
    /// 抬笔后的一条笔迹（draw）、橡皮擦这一笔擦掉的（erase）：各一次动作，可撤销。
    /// draw 命令的参数（sketch.rs 抬笔时拼好）。
    Draw(Value),
    Erase(Vec<Id>),
    /// 确认（true）或拒绝一条建议关系：from、to、关系类型。一次动作，可撤销。
    Restate { from: Id, to: Id, ty: String, confirm: bool },
    /// 确认整理留下的一条待确认（消息 id、第几块），记成一次撤销动作。
    Accept { message: Id, index: usize },
    /// 关窗口时 Ops 的 drop 发的：命令线程退出（不回复）。
    Quit,
}

pub enum Reply {
    /// 新卡片的实例 id（失败为 None）。
    Created(Option<Id>),
    Done,
    Opened { session: Option<Session>, messages: Vec<Message>, sessions: Vec<Session>, ai: AiInfo },
    /// 会话列表变了（后台整理跑完时主动推来的，不是哪个请求的回复，所以不占 pending）。
    Sessions(Vec<Session>),
    /// 一轮开始了：界面每帧从 turn.events 取事件（不阻塞）。
    Turn { session: Session, turn: TurnHandle, canvas: Option<Id> },
    Ai(AiInfo),
    /// 搜索结果：查询和（节点 id、标题）。
    Found(String, Vec<(Id, String)>),
    /// 历史版本的白板（只含这一块）。
    Canvas { region: Id, rev: u64, snap: Snapshot },
    /// 历史版本的组件（那时还没有就是 None）。
    Component { id: Id, rev: u64, comp: Option<kb_domain::Component> },
}

/// 界面这一侧：只管发请求。
pub struct Ops {
    tx: mpsc::Sender<Request>,
    worker: Option<thread::JoinHandle<()>>,
    /// 每日整理的定时器线程（organize_timer.rs）；cancel 通知它里面正在跑的整理停下。
    timer: Option<thread::JoinHandle<()>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Ops {
    /// 关窗口：让命令线程做完手上的请求后退出，并等它（定时器也拿着通道，所以靠 Quit 而不是关通道）。
    /// 已发出的拖动、编辑都会写完，知识库随之正常关掉，不靠进程退出时被硬杀。
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Request::Quit);
        if let Some(t) = &self.timer {
            t.thread().unpark();
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        // 定时器整理时也拿着命令层的强引用：等它停下，知识库才能在这里有序关掉。
        if let Some(t) = self.timer.take() {
            let _ = t.join();
        }
    }
}

impl Ops {
    /// reply 在命令线程上调用（发个事件就返回）。
    /// wake：AI 一轮里每来一个事件调用一次（界面醒来取事件）。
    pub fn spawn(engine: Arc<Engine>, vault: PathBuf, reply: impl Fn(Reply) + Send + 'static, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let timer = crate::organize_timer::spawn(Arc::downgrade(&engine), vault.clone(), tx.clone(), cancel.clone());
        let worker = thread::spawn(move || {
            let ai = Ai::new(engine.clone(), vault, wake);
            let mut w = Worker { engine, ai, undo: Vec::new(), redo: Vec::new() };
            // 第一件事：收拾空间（旧库第一次打开是把有包含关系的卡收进各自的框，一次可撤销的动作；之后没有要动的就不写）。
            // 放在命令线程上，打开知识库不用等它。
            w.act("settle", json!({}));
            for req in rx {
                if matches!(req, Request::Quit) {
                    break;
                }
                reply(w.handle(req));
            }
            // w 在这里释放：手里是命令层的最后一个强引用时，知识库就在这个线程上关掉（停监听、等写入线程）。
        });
        Self { tx, worker: Some(worker), timer: Some(timer), cancel }
    }

    pub fn send(&self, req: Request) {
        let _ = self.tx.send(req);
    }
}

struct Worker {
    engine: Arc<Engine>,
    ai: Ai,
    /// 每一项是一次动作的操作 id（按发生顺序）。
    undo: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
}

impl Worker {
    fn handle(&mut self, req: Request) -> Reply {
        // 每个请求都按此刻最新的快照规划，不用界面手里可能过时的那份。
        let snap = self.engine.store().snapshot();
        match req {
            Request::Shift(ids, delta) => self.shift(&snap, &ids, delta),
            Request::Create(pos) => return Reply::Created(self.create(&snap, pos)),
            Request::Patch { node, title, body } => self.patch(node, title, body),
            Request::Undo => self.undo(),
            Request::Redo => self.redo(),
            Request::Record(ops) => self.record(ops),
            Request::Open(id) => {
                let (session, messages) = self.ai.open(id);
                return Reply::Opened { session, messages, sessions: self.ai.sessions(), ai: self.ai.info() };
            }
            Request::Say { session, canvas, text } => match self.ai.say(session, canvas, text) {
                Ok((session, turn)) => return Reply::Turn { session, turn, canvas },
                Err(e) => eprintln!("发不出去：{e}"),
            },
            Request::SetKey(key) => return Reply::Ai(self.ai.set_key(Some(&key))),
            Request::ClearKey => return Reply::Ai(self.ai.set_key(None)),
            Request::SetModel(m) => return Reply::Ai(self.ai.set_model(&m)),
            Request::SetOrganize(t) => return Reply::Ai(self.ai.set_organize(&t)),
            Request::Organized(ops) => {
                self.record(ops);
                return Reply::Sessions(self.ai.sessions());
            }
            Request::Search(q) => return Reply::Found(q.clone(), self.search(&q)),
            Request::Arrange { region, pinned, spacing } => self.arrange(&snap, region, &pinned, spacing),
            Request::Canvas { region, rev } => return Reply::Canvas { region, rev, snap: canvas_at(&self.engine, region, rev) },
            Request::Component { id, rev } => {
                let v = self.run("read_component", json!({ "component_id": id, "rev": rev }));
                return Reply::Component { id, rev, comp: v.and_then(|v| serde_json::from_value(v).ok()) };
            }
            Request::Draw(args) => _ = self.act("draw", args),
            Request::Erase(ids) => _ = self.act("erase", json!({ "strokes": ids })),
            Request::Restate { from, to, ty, confirm } => {
                self.act(if confirm { "confirm_relation" } else { "reject_relation" }, json!({ "from": from, "to": to, "type": ty }));
            }
            Request::Accept { message, index } => {
                self.act("accept", json!({ "message": message, "index": index }));
            }
            Request::Quit => {}
        }
        Reply::Done
    }

    /// 一组操作记成一次动作（新动作让"重做"作废）；空组不记。
    fn record(&mut self, ops: Vec<String>) {
        if !ops.is_empty() {
            self.undo.push(ops);
            self.redo.clear();
        }
    }

    /// 执行一个命令，返回它的结果；失败打印原因（界面还没有错误位置）。
    fn run(&self, name: &str, args: Value) -> Option<Value> {
        self.engine.exec(name, args, &Ctx::new(Actor::User)).inspect_err(|e| eprintln!("{name} 失败：{e}")).ok()
    }

    /// 执行一次写入，成功就记成一次新动作（新动作让"重做"作废）。
    fn act(&mut self, name: &str, args: Value) -> Option<Value> {
        let out = self.run(name, args)?;
        if let Some(op) = out["op"].as_str() {
            self.record(vec![op.to_string()]);
        }
        Some(out)
    }

    fn shift(&mut self, snap: &Snapshot, ids: &[Id], delta: [f64; 2]) {
        let ids: std::collections::HashSet<&Id> = ids.iter().collect();
        let moves: Vec<Value> = snap
            .instances
            .iter()
            .filter(|i| ids.contains(&i.id))
            .map(|i| json!({ "name": "move", "args": { "instance": i.id, "pos": [i.pos[0] + delta[0], i.pos[1] + delta[1]] } }))
            .collect();
        if !moves.is_empty() {
            self.act("batch", json!({ "commands": moves }));
        }
    }

    /// 建卡 + 放到白板是一次操作（batch 里第二步用 "$0" 指第一步新建的节点）。
    /// 放进离 pos 最近的那张卡所在的区域（没有卡就放 main）。返回新实例。
    fn create(&mut self, snap: &Snapshot, pos: [f64; 2]) -> Option<Id> {
        let region = snap
            .instances
            .iter()
            .min_by(|a, b| d2(a.pos, pos).total_cmp(&d2(b.pos, pos)))
            .map_or_else(|| json!("main"), |i| json!(i.region));
        let out = self.act(
            "batch",
            json!({ "commands": [
                { "name": "create", "args": { "title": NEW_TITLE } },
                { "name": "place", "args": { "node": "$0", "region": region, "pos": pos } },
            ] }),
        )?;
        out["results"][1]["instance"].as_str()?.parse().ok()
    }

    fn search(&self, query: &str) -> Vec<(Id, String)> {
        let out = self.run("search", json!({ "query": query })).unwrap_or_default();
        let hits = out["hits"].as_array().cloned().unwrap_or_default();
        hits.iter().filter_map(|h| Some((h["id"].as_str()?.parse().ok()?, h["title"].as_str()?.to_string()))).collect()
    }

    /// 力导向排一块区域。边：两头都在这块区域里的关系，权重 1（主题的权重只管画哪条线，不管排法）。
    fn arrange(&mut self, snap: &Snapshot, region: Id, pinned: &[Id], spacing: f64) {
        let here: Vec<_> = snap.instances.iter().filter(|i| i.region == region).collect();
        let inst_of: std::collections::HashMap<Id, Id> = here.iter().map(|i| (i.node, i.id)).collect();
        let edges = snap
            .relations
            .iter()
            .filter(|r| r.live())
            .filter_map(|r| Some(kb_layout::Edge { a: *inst_of.get(&r.from)?, b: *inst_of.get(&r.to)?, weight: 1.0, lane: 0 }))
            .collect();
        let nodes = here.iter().map(|i| kb_layout::Node { id: i.id, pos: i.pos, pinned: pinned.contains(&i.id) }).collect();
        let force = kb_layout::get("force").expect("force 布局已注册");
        let moves: Vec<Value> = force
            .run(&kb_layout::Input { nodes, edges, spacing })
            .into_iter()
            .map(|(inst, pos)| json!({ "name": "move", "args": { "instance": inst, "pos": pos } }))
            .collect();
        if moves.is_empty() {
            return;
        }
        let ctx = Ctx { expected_rev: Some(snap.rev), ..Ctx::new(Actor::User) };
        match self.engine.exec("batch", json!({ "commands": moves }), &ctx) {
            Ok(out) => {
                if let Some(op) = out["op"].as_str() {
                    self.record(vec![op.to_string()]);
                }
            }
            Err(e) => eprintln!("整理布局作废（库在算的时候被改过，或者别的原因）：{e}"),
        }
    }

    fn patch(&mut self, node: Id, title: Option<String>, body: Option<String>) {
        if title.is_some() || body.is_some() {
            self.act("patch", json!({ "node": node, "title": title, "body": body }));
        }
    }

    /// 撤销最近一次动作：组里的操作倒着撤。中途撤不动（冲突，或最早的几条已归档）就停在那里，
    /// 已经撤掉的那几条照样能重做——不然整轮 AI 撤了一半，剩下的既撤不动也做不回。
    fn undo(&mut self) {
        let Some(group) = self.undo.pop() else { return };
        let mut undone: Vec<String> = group.iter().rev().take_while(|op| self.run("undo", json!({ "op": op })).is_some()).cloned().collect();
        if !undone.is_empty() {
            undone.reverse();
            self.redo.push(undone);
        }
    }

    /// 重做最近撤销的动作：组里的操作按原顺序再做，得到的新操作成为新的一组（中途停下时，做成的那几条照样能再撤销）。
    fn redo(&mut self) {
        let Some(group) = self.redo.pop() else { return };
        let done: Vec<String> = group.iter().map_while(|op| self.run("redo", json!({ "op": op }))?["op"].as_str().map(String::from)).collect();
        if !done.is_empty() {
            self.undo.push(done);
        }
    }
}

/// 区域在版本 rev 时的样子（命令层的 read_canvas，走回放缓存）。取不到（那时没有这块白板）就是空白板：
/// 预览画一块空的，不反复重取。截图也用它，和窗口里取预览是同一条路。
pub fn canvas_at(engine: &Engine, region: Id, rev: u64) -> Snapshot {
    let view = engine.exec("read_canvas", json!({ "canvas_id": region, "rev": rev }), &Ctx::new(Actor::User)).inspect_err(|e| eprintln!("read_canvas 失败：{e}")).ok();
    view.and_then(|v| crate::chat::preview::from_view(&v, rev)).unwrap_or(Snapshot { rev, ..Snapshot::default() })
}

fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}
