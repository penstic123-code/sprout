//! 界面发出的写入：一个命令线程执行（UI 线程不写盘、不等写入，architecture.md 第 3 节）。
//! 用户在画布上的每个动作都翻译成命令层的命令（和 CLI、AI 走同一条路），由 kb-store 的写入线程落盘；
//! 结果经快照回来：每个请求做完都回一个 `Reply`，此时快照已经发布，界面据此丢掉乐观的临时状态。
//! 撤销 / 重做的历史也在这个线程里，按"一次动作"为单位；AI 的一整轮（`Record`）也作为一组记进来。
//! 聊天的读写（读历史、建会话、存密钥、换模型）也在这里做，界面线程不碰磁盘；AI 怎么接在 ai.rs。
//! kb-cli、kb-mcp 经本机管道转发来的命令调用（kb-bridge）也排进这个线程：和界面的动作一个队列、进同一份撤销历史，
//! 写完快照照常发布，界面马上看到。

use std::{path::PathBuf, sync::{Arc, mpsc::{self, RecvTimeoutError}}, thread};

use kb_ai::TurnHandle;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Message, Session, Snapshot, media::Media};
use kb_scene::ui::Proposed;
use kb_theme::Theme;
use serde_json::{json, Value};

use crate::{ai::{Ai, AiInfo}, organize_timer, settings::Settings, transfer::{self, Kind, Phase}};

/// 新建卡片的标题；用户马上会改，留空的话命令层不接受。
const NEW_TITLE: &str = "新卡片";
/// 工具条"框"新建的框的名字。
const NEW_FRAME: &str = "新区域";

pub enum Request {
    /// 拖动松手：这些实例各平移 delta（当前空间 here 的单位），落到空间 into（框的实例 id；None = 根空间）里，一次操作。
    /// into 和实例原来的父级不同就是拖进 / 拖出框（`move` 带 `parent`）。
    Shift { ids: Vec<Id>, delta: [f64; 2], here: Option<Id>, into: Option<Id> },
    /// 在当前空间 here（None = 根空间）的位置 pos 建一张卡；kind 是功能名（None = 命令层的默认，普通卡；"text" = 自由文字）。
    /// style：新实例的样式覆盖文本（新建便签：卡面和颜色一步写好）。
    Create { pos: [f64; 2], here: Option<Id>, kind: Option<&'static str>, style: Option<String> },
    /// 建一张不摆上白板的草稿（就在收集盒里）：沉浸空白纸（＋、Ctrl+Alt+N）。回 Drafted。
    Draft,
    /// 保存编辑：只带真的变了的字段。resize：同时把这个实例改成这么大（自由文字按新正文重算的高），和改字一个 batch、一次撤销。
    Patch { node: Id, title: Option<String>, body: Option<String>, resize: Option<(Id, [f64; 2])> },
    /// 编辑页写回改过的块：正文里 range 这段（应当还是 old）换成 new，走 patch。别处在这期间改了正文时的落点见 kb_domain::rewrite（改动不丢）。回 Rewrote。
    /// join：接着上一次写回算同一次撤销（同一块里连续打字）。
    Rewrite { node: Id, range: std::ops::Range<usize>, old: String, new: String, join: bool },
    /// 四角缩放松手：实例的新中心和新尺寸（它所在空间的局部坐标）。一次动作。
    Resize { inst: Id, pos: [f64; 2], size: [f64; 2] },
    /// 拖进来、粘贴来的文件放上白板：每个文件带它认出来的媒体种类，尺寸在这条线程上量（drop_in.rs `size`，要主题）。
    /// 第一个的中心在 at（当前空间 here 的坐标），其余往右依次排开；into 是鼠标下的框（None = 留在 here）。一个 batch，一次撤销。
    Attach { files: Vec<(PathBuf, Media)>, at: [f64; 2], here: Option<Id>, into: Option<Id>, theme: Arc<Theme> },
    /// 编辑页插图（design/editor.md「插入图片」）：这些图片依次插进笔记 node，第一张在第 after 块后面（None = 接在最后），后面的接着排。
    /// 每张一步 `attach`（带 into），一个 batch，一次撤销；复制进 files/ 的文件撤销时留着。
    Insert { node: Id, files: Vec<PathBuf>, after: Option<usize> },
    /// Ctrl+V：在这条线程上读剪贴板（paste.rs），能放的文件回 Pasted，界面再发 Attach。
    Paste,
    Undo,
    Redo,
    /// AI 一轮改白板的操作 id：记成一次动作，Ctrl+Z 一下撤掉整轮。
    Record(Vec<String>),
    /// 读会话和它的消息（None = 最近一个；打开程序时发这个，同时准备好 AI）。
    Open(Option<Id>),
    /// 发一句话；session 为 None（新对话）时先建会话，标题取这句话的开头。
    Say { session: Option<Id>, canvas: Option<Id>, text: String },
    /// 存 API 密钥（Windows 凭据管理器），换模型（写进知识库的 settings.toml）；之后 AI 按新设置重建。
    SetKey(String),
    SetModel(kb_ai::Task, String),
    /// 每日整理的时刻（"HH:MM"，空 = 关），写进知识库的 settings.toml。
    SetOrganize(String),
    /// 聊天选中的几轮留成卡 / 做成白板（keep 命令的参数，intents.rs 拼好）。一次动作，可撤销。
    Keep(Value),
    /// 设置页的一项（字体、桌面、画笔；path 是表名一路下去到键，如 ["look", "style"]）写进知识库的 settings.toml，回 Look（重读后的设置）。
    SetLook(&'static [&'static str], toml::Value),
    /// 搜索（混合检索，只读）：结果回 Found。
    Search(String),
    /// 页面要的一个只读命令（闪卡页的 decks、deck_cards）：结果原样回 Read（命令名、回答；失败是 Null）。
    /// 页面只经命令拿数据、自己解读回答（recall_page/data.rs），不在这里给每个只读命令各加一种请求。
    Read(&'static str, Value),
    /// 页面要的一个写命令（闪卡复习的 review、改评前的 undo，收集盒的 place、undo、batch）：记成一次动作（可撤销），回答原样回 Read（失败是 Null）。
    Act(&'static str, Value),
    /// 个人页的数（只读）：`note_stats` 和 `usage_days` 两个命令的回答，回 Stats。
    Stats,
    /// 整理布局（力导向）：当前空间 space（None = 根空间）里、这块区域的卡按关系重新排，pinned 的不动。按此刻的快照算，带着它的版本号提交，
    /// 期间库被改过就整次作废（命令层的版本检查），不覆盖别人的改动。
    Arrange { space: Option<Id>, region: Id, pinned: Vec<Id>, spacing: f64 },
    /// 取嵌入白板在那个版本时的样子（预览卡用，只读，走命令层的回放缓存）：结果回 Canvas。
    Canvas { region: Id, rev: u64 },
    /// 取聊天里进度卡在那个版本时的组件（只读，走回放缓存）：结果回 Component。
    Component { id: Id, rev: u64 },
    /// 抬笔后的一条笔迹（draw）、橡皮擦这一笔擦掉的（erase）：各一次动作，可撤销。
    /// draw 命令的参数（sketch.rs 抬笔时拼好）。
    Draw(Value),
    /// 改设置 `[pen]` 下的一项（画笔小纸的粗细、透明度、橡皮擦、收藏、最近用色，pen.rs）：路径和值。
    Pen(Vec<String>, toml::Value),
    /// 自建页面的一下（user_page/）：update_page 的参数（建主页、新页面、加块、拿掉块；删页面走 delete）。一次动作，可撤销。
    Page(Value),
    /// 页面上松手的一下：拖着的那块和被它往下推的几块（组件 id、新中心、新大小，页面坐标），一个 batch 的 move，一次撤销。
    Blocks(Vec<(Id, [f64; 2], [f64; 2])>),
    Erase(Vec<Id>),
    /// 确认（true）或拒绝一条建议关系：from、to、关系类型。一次动作，可撤销。
    Restate { from: Id, to: Id, ty: String, confirm: bool },
    /// 连一条线或改线上的说明（connect）：两头是卡（节点）id；ty 不写用默认类型；note 空串 = 清掉说明。一次动作，可撤销。
    Connect { from: Id, to: Id, ty: Option<String>, note: Option<String> },
    /// 浮条点的一下（颜色、卡面、边框、标题、字号、区域样式、封面）落到这些实例上，覆盖里别的键原样留下。按命令线程此刻的快照改（Restyle），
    /// 一个 batch 写完：一次动作，撤销一下全回去。覆盖文本解析不了的实例不改，回 Restyled 报几张没改。
    Restyle { ids: std::collections::HashSet<Id>, edit: kb_theme::PatchEdit },
    /// 视图里点了方框、或把卡拖进视图松手（design/views.md）：这些卡（节点 id）各写这些属性（属性名，frontmatter 写法的值）。
    /// 一个 batch 的 set_property，一次动作，可撤销。
    SetProps { nodes: Vec<Id>, props: Vec<(String, String)> },
    /// 把卡拖到视图里的一张卡上（目标树的节点、规划页的中期目标）：挂到它下面、断开旧的目标父级（reparent）。一次动作，可撤销。
    Reparent { nodes: Vec<Id>, to: Id },
    /// 白板工具条的"框"：新建一个框放在这些实例的正中（here 空间的坐标），把它们挪进去。建、放、挪是一个 batch，一次撤销。
    Frame { ids: Vec<Id>, here: Option<Id> },
    /// 弯一条线（bend）：at 是弦上的 [沿弦, 离弦]（kb_domain::Bend），None = 回到自动走线。一次动作，可撤销。
    Bend { from: Id, to: Id, ty: String, at: Option<[f32; 2]> },
    /// 确认整理留下的一条待确认（消息 id、第几块），记成一次撤销动作。
    Accept { message: Id, index: usize },
    /// 拒绝整理留下的一条待确认（同 Accept 的参数）。
    Decline { message: Id, index: usize },
    /// 整理线程跑完送回来的整轮操作 id（内部请求，界面不发）：记成一次动作，回 Sessions。
    Organized(Vec<String>),
    /// kb-cli、kb-mcp 经管道转发来的一次命令调用（管道线程发的，界面不发）：执行后把回答交回管道线程，写入记成一次动作。
    /// 不回 Reply（不是界面的请求，不占 pending）；快照经 feed 照常通知界面。
    Remote(kb_bridge::Call, mpsc::Sender<Result<Value, String>>),
    /// 导入：这些文件、文件夹（Obsidian 库）导进收集盒（kb-import，一次一个；已经在导就不再起）。批次由导入线程直接交给命令层（和整理线程同一种），
    /// 跑完它们的操作 id 经 `Transfer` 回来记成一次动作。回 Done，进度回 `Reply::Transfer`。
    Import(Vec<PathBuf>),
    /// 导出到库外的文件夹（design/export.md）：notes = Markdown + 附件，boards = JSON Canvas。只读库，不进撤销。回 Done。
    Export { dir: PathBuf, notes: bool, boards: bool },
    /// 停下导入或导出（停在当前批 / 当前单元之后）。回 Done。
    Stop(Kind),
    /// 导入、导出线程送回来的进度和结果（内部请求，界面不发）：导入做完时 ops 记成一次动作。回 Transfer。
    Transfer { kind: Kind, phase: Phase, ops: Vec<String> },
    /// 关窗口时 Ops 的 drop 发的：命令线程退出（不回复）。
    Quit,
}

impl Request {
    /// 确认（`accept`）或拒绝整理留下的一条待确认（消息 id、第几块）：聊天栏的按钮和白板的虚线框都发这个。
    pub fn resolve((message, index): (Id, usize), accept: bool) -> Request {
        if accept { Request::Accept { message, index } } else { Request::Decline { message, index } }
    }
}

pub enum Reply {
    /// 新卡片的实例 id（失败为 None）。
    Created(Option<Id>),
    /// 收集盒新纸的笔记 id（失败为 None）。
    Drafted(Option<Id>),
    /// 剪贴板里能放上白板的文件（图片数据已经存进 files/，这里是那一份的路径）。
    Pasted(Vec<PathBuf>),
    Done,
    /// 编辑页的一次写回做完了：ok = 写进库了；false 时界面把这次编辑重新记成没写回（草稿留着，停手后再写）。
    Rewrote { node: Id, ok: bool },
    /// 浮条改完：skipped 张卡的覆盖是手写的、解析不了，没有改。
    Restyled { skipped: usize },
    Opened { session: Option<Session>, messages: Vec<Message>, sessions: Vec<Session>, ai: AiInfo, proposals: Vec<Proposed>, settings: Arc<Settings> },
    /// 会话列表和待确认的提议变了（后台整理跑完时主动推来的，不是哪个请求的回复，所以不占 pending）。
    Sessions(Vec<Session>, Vec<Proposed>),
    /// 确认、拒绝、撤销、重做之后从库里重读的待确认提议（整理会话里还没点的）。
    Proposals(Vec<Proposed>),
    /// 一轮开始了：界面每帧从 turn.events 取事件（不阻塞）。
    Turn { session: Session, turn: TurnHandle, canvas: Option<Id> },
    Ai(AiInfo),
    /// 导入或导出的进度和结果（后台线程主动推来的，不是哪个请求的回复，所以不占 pending）。
    Transfer(Kind, Phase),
    /// SetLook 写完重读的设置：外壳按它换主题层（window.rs），设置页、白板的笔按它显示。
    Look(Arc<Settings>),
    /// 搜索结果：查询和各条（节点 id、标题、摘要）。
    Found(String, Vec<crate::search::Hit>, Vec<crate::search::ChatHit>),
    /// 只读命令 Read 的回答：命令名、回答（失败是 Null）。
    Read(&'static str, Value),
    /// 个人页的数：`note_stats`、`usage_days` 的原样回答（读不到是 Null），由 me_data.rs 读成页面要的样子。
    Stats { notes: Value, usage: Value },
    /// 历史版本的白板（只含这一块）。
    Canvas { region: Id, rev: u64, snap: Snapshot },
    /// 历史版本的组件（那时还没有就是 None）。
    Component { id: Id, rev: u64, comp: Option<kb_domain::Component> },
}

/// 界面这一侧：只管发请求。
pub struct Ops {
    tx: mpsc::Sender<Request>,
    worker: Option<thread::JoinHandle<()>>,
    /// 本机管道（kb-bridge）：开着时 kb-cli、kb-mcp 的调用转发到这里。
    bridge: Option<kb_bridge::Listener>,
}

impl Drop for Ops {
    /// 关窗口：命令线程做完手上的请求，让正在跑的整理在当前一步停下并等它，再退出；这里等命令线程。
    /// 已发出的拖动、编辑都会写完，知识库随之正常关掉，不靠进程退出时被硬杀。
    fn drop(&mut self) {
        // 先关管道（等它答完手上那句），之后不会再有转发来的调用排在 Quit 后面；管道没了再放库，下一个主人才能建同名管道。
        self.bridge.take();
        let _ = self.tx.send(Request::Quit);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl Ops {
    /// reply 在命令线程上调用（发个事件就返回）。
    /// wake：AI 一轮里每来一个事件调用一次（界面醒来取事件）。
    pub fn spawn(engine: Arc<Engine>, vault: PathBuf, reply: impl Fn(Reply) + Send + 'static, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        let back = tx.clone();
        let vault_dir = vault.clone();
        let worker = thread::spawn(move || {
            let ai = Ai::new(engine.clone(), vault.clone(), wake);
            let mut w = Worker { engine, ai, vault, history: History::default(), timer: organize_timer::Timer::new(), back: back.clone(), jobs: Default::default() };
            // 第一件事：收拾空间（旧库第一次打开是把有包含关系的卡收进各自的框，一次可撤销的动作；之后没有要动的就不写）。
            // 放在命令线程上，打开知识库不用等它。
            w.act("settle", json!({}));
            // 每日整理的定时检查也在这里：等请求最多等到下一次看钟，每处理完一个请求或等到时刻都看一眼（按截止时刻，不靠超时）。
            // 整理本身在整理线程上跑（organize_timer.rs），期间请求照常处理；跑完它发 Organized 回来。
            loop {
                match rx.recv_timeout(w.timer.wait()) {
                    Ok(Request::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Request::Remote(call, back)) => w.remote(&call, back),
                    Ok(req) => reply(w.handle(req)),
                    Err(RecvTimeoutError::Timeout) => {}
                }
                let back = back.clone();
                w.timer.check(&w.engine, &w.vault, w.ai.organize_settings(), move |ops| _ = back.send(Request::Organized(ops)));
            }
            w.timer.stop();
            w.stop_transfers();
            // w 在这里释放：手里是命令层的最后一个强引用时，知识库就在这个线程上关掉（停监听、等写入线程）。
        });
        let pipe = tx.clone();
        let bridge = kb_bridge::serve(&vault_dir, move |call| {
            let (back, answer) = mpsc::channel();
            pipe.send(Request::Remote(call, back)).map_err(|_| "程序正在关闭".to_string())?;
            answer.recv().map_err(|_| "程序正在关闭".to_string())?
        })
        .inspect_err(|e| eprintln!("开不了本机管道，kb 命令和 MCP 要等程序关掉才能用这个库：{e}"))
        .ok();
        Self { tx, worker: Some(worker), bridge }
    }

    pub fn send(&self, req: Request) {
        let _ = self.tx.send(req);
    }
}

struct Worker {
    engine: Arc<Engine>,
    ai: Ai,
    vault: PathBuf,
    history: History,
    /// 每日整理：下次看钟的时刻、正在跑的整理线程。
    timer: organize_timer::Timer,
    /// 导入、导出线程把进度送回命令线程的口子。
    back: mpsc::Sender<Request>,
    /// 正在跑的导入、导出（各最多一个）。
    jobs: Jobs,
}

#[derive(Default)]
struct Jobs {
    import: Option<kb_import::Handle>,
    export: Option<kb_import::Handle>,
}

impl Jobs {
    fn slot(&mut self, kind: Kind) -> &mut Option<kb_import::Handle> {
        match kind {
            Kind::Import => &mut self.import,
            Kind::Export => &mut self.export,
        }
    }
}

/// 撤销 / 重做栈：每一项是一次动作的操作 id（按发生顺序）。
#[derive(Default)]
struct History {
    undo: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
    /// 最上面那组撤销是编辑页的写回，下一次带 join 的写回并进这组。别的动作、撤销都让它失效。
    typing: bool,
}

impl History {
    /// 一组操作记成一次动作（新动作让"重做"作废）；空组不记。
    fn record(&mut self, ops: Vec<String>) {
        self.typing = false;
        if !ops.is_empty() {
            self.undo.push(ops);
            self.redo.clear();
        }
    }

    /// 编辑页写回了一次：join（同一块里接着打的字）且上一个动作也是写回，就并进那一组，一次撤销撤掉。
    fn typed(&mut self, op: String, join: bool) {
        match self.undo.last_mut() {
            Some(group) if join && self.typing => group.push(op),
            _ => self.record(vec![op]),
        }
        self.redo.clear();
        self.typing = true;
    }
}

impl Worker {
    fn handle(&mut self, req: Request) -> Reply {
        // 每个请求都按此刻最新的快照规划，不用界面手里可能过时的那份。
        let snap = self.engine.store().snapshot();
        match req {
            Request::Shift { ids, delta, here, into } => {
                let moves = drop_moves(&snap, self.engine.settings().space.geometry(), &ids, delta, here, into);
                if !moves.is_empty() {
                    self.act("batch", json!({ "commands": moves }));
                }
            }
            Request::SetProps { nodes, props } => {
                let steps: Vec<Value> = nodes
                    .iter()
                    .flat_map(|n| props.iter().map(move |(k, v)| json!({ "name": "set_property", "args": { "node": n, "key": k, "value": v } })))
                    .collect();
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Reparent { nodes, to } => {
                let steps: Vec<Value> = nodes.iter().filter(|&&n| n != to).map(|n| json!({ "name": "reparent", "args": { "node": n, "to": to } })).collect();
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Create { pos, here, kind, style } => return Reply::Created(self.create(&snap, pos, here, kind, style)),
            Request::Frame { ids, here } => {
                if let Some(steps) = frame_steps(&snap, self.engine.settings().space.geometry(), &ids, here) {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Draft => return Reply::Drafted(self.act("create", json!({ "title": NEW_TITLE })).and_then(|o| o["id"].as_str()?.parse().ok())),
            Request::Patch { node, title, body, resize } => self.patch(&snap, node, title, body, resize),
            Request::Rewrite { node, range, old, new, join } => return Reply::Rewrote { node, ok: self.rewrite(&snap, node, range, &old, &new, join) },
            Request::Resize { inst, pos, size } => _ = self.act("move", json!({ "instance": inst, "pos": pos, "size": size })),
            Request::Attach { files, at, here, into, theme } => {
                let files: Vec<_> = files.into_iter().map(|(f, m)| {
                    let s = crate::drop_in::size(&theme, &f, m);
                    (f, s)
                }).collect();
                let steps = attach_steps(&snap, self.engine.settings().space.geometry(), &files, at, here, into);
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Insert { node, files, after } => {
                let steps: Vec<Value> = files
                    .iter()
                    .enumerate()
                    .map(|(k, file)| json!({ "name": "attach", "args": { "file": file, "into": { "note": node, "after_block": after.map(|a| a + k) } } }))
                    .collect();
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Paste => match crate::paste::take(self.engine.store(), &self.vault) {
                Ok(files) => return Reply::Pasted(files),
                Err(e) => eprintln!("读不了剪贴板：{e}"),
            },
            Request::Undo => {
                self.undo();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Redo => {
                self.redo();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Record(ops) => self.record(ops),
            Request::Open(id) => {
                let (session, messages) = self.ai.open(id);
                return Reply::Opened { session, messages, sessions: self.ai.sessions(), ai: self.ai.info(), proposals: self.ai.proposals(), settings: self.ai.settings() };
            }
            Request::Say { session, canvas, text } => match self.ai.say(session, canvas, text) {
                Ok((session, turn)) => return Reply::Turn { session, turn, canvas },
                Err(e) => eprintln!("发不出去：{e}"),
            },
            Request::SetKey(key) => return Reply::Ai(self.ai.set_key(Some(&key))),
            Request::SetModel(task, m) => return Reply::Ai(self.ai.set_model(task, &m)),
            Request::SetOrganize(t) => return Reply::Ai(self.ai.set_organize(&t)),
            Request::SetLook(path, v) => return Reply::Look(self.ai.set_look(path, v)),
            Request::Search(q) => return Reply::Found(q.clone(), self.search(&q), self.search_chats(&q)),
            Request::Read(name, args) => return Reply::Read(name, self.run(name, args).unwrap_or_default()),
            Request::Act(name, args) => return Reply::Read(name, self.act(name, args).unwrap_or_default()),
            Request::Stats => {
                let ask = |name| self.run(name, json!({})).unwrap_or(Value::Null);
                return Reply::Stats { notes: ask("note_stats"), usage: ask("usage_days") };
            }
            Request::Arrange { space, region, pinned, spacing } => self.arrange(&snap, space, region, &pinned, spacing),
            Request::Canvas { region, rev } => return Reply::Canvas { region, rev, snap: canvas_at(&self.engine, region, rev) },
            Request::Component { id, rev } => return Reply::Component { id, rev, comp: component_at(&self.engine, id, rev) },
            Request::Keep(args) => _ = self.act("keep", args),
            Request::Draw(args) => _ = self.act("draw", args),
            Request::Pen(path, value) => {
                let path: Vec<&str> = std::iter::once("pen").chain(path.iter().map(String::as_str)).collect();
                if let Err(e) = kb_settings::set(&self.vault, &path, value) {
                    eprintln!("画笔设置写不了：{e}");
                }
            }
            Request::Page(args) => _ = self.act("update_page", args),
            Request::Blocks(moves) => {
                let steps: Vec<Value> = moves.iter().map(|(id, pos, size)| json!({ "name": "move", "args": { "instance": id, "pos": pos, "size": size } })).collect();
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
            }
            Request::Erase(ids) => _ = self.act("erase", json!({ "strokes": ids })),
            Request::Restate { from, to, ty, confirm } => {
                self.act(if confirm { "confirm_relation" } else { "reject_relation" }, json!({ "from": from, "to": to, "type": ty }));
            }
            Request::Connect { from, to, ty, note } => {
                self.act("connect", json!({ "from": from, "to": to, "type": ty, "note": note }));
            }
            Request::Restyle { ids, edit } => {
                let (steps, skipped) = restyle_steps(&snap, &ids, &edit);
                if !steps.is_empty() {
                    self.act("batch", json!({ "commands": steps }));
                }
                return Reply::Restyled { skipped };
            }
            Request::Bend { from, to, ty, at } => _ = self.act("bend", json!({ "from": from, "to": to, "type": ty, "at": at })),
            Request::Accept { message, index } => {
                self.act("accept", json!({ "message": message, "index": index }));
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Decline { message, index } => {
                self.act("decline", json!({ "message": message, "index": index }));
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Organized(ops) => {
                self.timer.finished();
                self.record(ops);
                return Reply::Sessions(self.ai.sessions(), self.ai.proposals());
            }
            Request::Import(sources) => self.import(sources),
            Request::Export { dir, notes, boards } => self.export(dir, notes, boards),
            Request::Stop(kind) => self.jobs.slot(kind).iter().for_each(kb_import::Handle::cancel),
            Request::Transfer { kind, phase, ops } => {
                if !phase.running() {
                    // 线程发完最后一个事件就退出：这里放手，不等它。
                    *self.jobs.slot(kind) = None;
                }
                self.record(ops);
                return Reply::Transfer(kind, phase);
            }
            Request::Quit | Request::Remote(..) => {}
        }
        Reply::Done
    }

    fn record(&mut self, ops: Vec<String>) {
        self.history.record(ops);
    }

    /// 起一次导入：库外的东西是用户已有的，直接 confirmed（不让每日整理逐张过）。批次在导入线程上由命令层执行，
    /// 命令层的写入仍只有一个写入线程；起不来（设置读不了）或已经在导入就把原因推回界面。
    fn import(&mut self, sources: Vec<PathBuf>) {
        if self.jobs.import.is_some() || sources.is_empty() {
            return;
        }
        let settings = match kb_import::Settings::load(Some(&self.vault)) {
            Ok(s) => s,
            Err(e) => return self.push(Kind::Import, Phase::Failed(e)),
        };
        let job = kb_import::Job { store: self.engine.shared_store(), vault: self.vault.clone(), sources, status: kb_domain::Status::Confirmed, settings };
        let engine = self.engine.clone();
        let submit = move |args, op| engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::User) }).map_err(|e| e.to_string());
        let back = self.back.clone();
        self.jobs.import = Some(kb_import::spawn(job, submit, move |e| {
            let (phase, ops) = transfer::import_phase(e);
            let _ = back.send(Request::Transfer { kind: Kind::Import, phase, ops });
        }));
    }

    /// 起一次导出（只读，界面选好的文件夹不合格时 `export::run` 一开始就报错，原因原样推回界面）。
    fn export(&mut self, dir: PathBuf, notes: bool, boards: bool) {
        if self.jobs.export.is_some() {
            return;
        }
        let settings = match kb_import::export::Settings::load(Some(&self.vault)) {
            Ok(s) => s,
            Err(e) => return self.push(Kind::Export, Phase::Failed(e)),
        };
        let job = kb_import::export::Job { store: self.engine.shared_store(), vault: self.vault.clone(), out: dir, notes, boards, geometry: self.engine.settings().space.geometry(), settings };
        let back = self.back.clone();
        self.jobs.export = Some(kb_import::export::spawn(job, move |e| {
            let _ = back.send(Request::Transfer { kind: Kind::Export, phase: transfer::export_phase(e), ops: Vec::new() });
        }));
    }

    /// 没起成的活：把原因当作它的结果排回自己的队列，界面走同一条路收。
    fn push(&self, kind: Kind, phase: Phase) {
        let _ = self.back.send(Request::Transfer { kind, phase, ops: Vec::new() });
    }

    /// 关窗口：让正在跑的导入、导出在当前一步停下并等它们（写了一半的批次不被硬杀）。
    fn stop_transfers(&mut self) {
        for h in [self.jobs.import.take(), self.jobs.export.take()].into_iter().flatten() {
            h.cancel();
            h.join();
        }
    }

    /// 转发来的调用：和直接开库时同一个 `kb_bridge::answer`，actor 照旧是 mcp / cli；写入记成一次动作（Ctrl+Z 撤得掉）。
    fn remote(&mut self, call: &kb_bridge::Call, back: mpsc::Sender<Result<Value, String>>) {
        let answer = kb_bridge::answer(&self.engine, call);
        if let Some(op) = answer.op {
            self.record(vec![op]);
        }
        let _ = back.send(answer.reply);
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

    /// 建卡 + 放到白板是一次操作（batch 里第二步用 "$0" 指第一步新建的节点）。
    /// 在框里就放进这个框（区域跟框）；在根空间放进 pos 落在的区域（`Snapshot::region_at`；库里一块区域都没有就放 main）。返回新实例。
    fn create(&mut self, snap: &Snapshot, pos: [f64; 2], here: Option<Id>, kind: Option<&str>, style: Option<String>) -> Option<Id> {
        let out = self.act(
            "batch",
            json!({ "commands": [
                { "name": "create", "args": { "title": NEW_TITLE, "kind": kind } },
                { "name": "place", "args": place_args(snap, json!("$0"), pos, here, style) },
            ] }),
        )?;
        out["results"][1]["instance"].as_str()?.parse().ok()
    }

    fn search(&self, query: &str) -> Vec<crate::search::Hit> {
        let out = self.run("search", json!({ "query": query })).unwrap_or_default();
        let hits = out["hits"].as_array().cloned().unwrap_or_default();
        let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        hits.iter()
            .filter_map(|h| Some(crate::search::Hit { id: h["id"].as_str()?.parse().ok()?, title: h["title"].as_str()?.to_string(), snippet: one_line(h["snippet"].as_str().unwrap_or("")), kind: h["kind"].as_str().unwrap_or("note").to_string(), region: h["region"].as_str().map(String::from), region_id: h["region_id"].as_str().and_then(|s| s.parse().ok()), tag_color: None }))
            .collect()
    }

    /// 搜对话（search_chat 命令），摘要折成一行。
    fn search_chats(&self, query: &str) -> Vec<crate::search::ChatHit> {
        let out = self.run("search_chat", json!({ "query": query })).unwrap_or_default();
        let hits = out["hits"].as_array().cloned().unwrap_or_default();
        let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        hits.iter()
            .filter_map(|h| Some(crate::search::ChatHit { id: h["session"].as_str()?.parse().ok()?, title: h["title"].as_str()?.to_string(), snippet: one_line(h["snippet"].as_str().unwrap_or("")) }))
            .collect()
    }

    /// 力导向排当前空间里的一块区域（坐标都是这个空间的局部坐标）。边：两头都在这里的关系，权重 1（主题的权重只管画哪条线，不管排法）。
    fn arrange(&mut self, snap: &Snapshot, space: Option<Id>, region: Id, pinned: &[Id], spacing: f64) {
        let here: Vec<_> = snap.instances.iter().filter(|i| i.parent == space && i.region == region).collect();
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

    /// 改字；带 resize 时和改尺寸（move 到原位、带 size）合成一个 batch。
    fn patch(&mut self, snap: &Snapshot, node: Id, title: Option<String>, body: Option<String>, resize: Option<(Id, [f64; 2])>) {
        let mut steps = Vec::new();
        if title.is_some() || body.is_some() {
            steps.push(json!({ "name": "patch", "args": { "node": node, "title": title, "body": body } }));
        }
        if let Some(i) = resize.and_then(|(id, size)| snap.instance(id).filter(|i| i.size != Some(size)).map(|i| (i, size))) {
            steps.push(json!({ "name": "move", "args": { "instance": i.0.id, "pos": i.0.pos, "size": i.1 } }));
        }
        if !steps.is_empty() {
            self.act("batch", json!({ "commands": steps }));
        }
    }

    /// 编辑页写回一段（Request::Rewrite），返回写进去没有。落点按 kb_domain::rewrite::splice：原处、整块出现的最近处，
    /// 都对不上就接在正文末尾——改动不丢。没写进去（笔记没了、库写不进）回 false，界面留着草稿下次再写。
    fn rewrite(&mut self, snap: &Snapshot, node: Id, range: std::ops::Range<usize>, old: &str, new: &str, join: bool) -> bool {
        let Some(body) = snap.nodes.get(&node).map(|n| &n.body) else {
            eprintln!("写不回：笔记 {node:?} 不在了");
            return false;
        };
        let next = kb_domain::rewrite::splice(body, range, old, new);
        let Some(op) = self.run("patch", json!({ "node": node, "body": next })).and_then(|o| o["op"].as_str().map(String::from)) else { return false };
        self.history.typed(op, join);
        true
    }

    /// 撤销最近一次动作：组里的操作倒着撤。中途撤不动（冲突，或最早的几条已归档）就停在那里，
    /// 已经撤掉的那几条照样能重做——不然整轮 AI 撤了一半，剩下的既撤不动也做不回。
    fn undo(&mut self) {
        self.history.typing = false;
        let Some(group) = self.history.undo.pop() else { return };
        let mut undone: Vec<String> = group.iter().rev().take_while(|op| self.run("undo", json!({ "op": op })).is_some()).cloned().collect();
        if !undone.is_empty() {
            undone.reverse();
            self.history.redo.push(undone);
        }
    }

    /// 重做最近撤销的动作：组里的操作按原顺序再做，得到的新操作成为新的一组（中途停下时，做成的那几条照样能再撤销）。
    fn redo(&mut self) {
        let Some(group) = self.history.redo.pop() else { return };
        let done: Vec<String> = group.iter().map_while(|op| self.run("redo", json!({ "op": op }))?["op"].as_str().map(String::from)).collect();
        if !done.is_empty() {
            self.history.undo.push(done);
        }
    }
}

/// 浮条的一下 → 每个实例一步 style（覆盖没变的不写），和解析不了、没改的实例个数。
/// 合并放在这里而不是 style 命令里：命令层只存文本、不认识主题的覆盖格式。
/// style 命令写的是整份覆盖（文本 + 留白档）：留白档原样带上。
fn restyle_steps(snap: &Snapshot, ids: &std::collections::HashSet<Id>, edit: &kb_theme::PatchEdit) -> (Vec<Value>, usize) {
    let mut skipped = 0;
    let steps = snap
        .instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .filter_map(|i| {
            edit.apply(i.style.as_deref()).map_or_else(
                |e| {
                    eprintln!("实例 {:?} 的样式覆盖解析不了，浮条没改它：{e}", i.id);
                    skipped += 1;
                    None
                },
                |style| (style != i.style).then(|| json!({ "name": "style", "args": { "target": i.id, "style": style, "pad": i.pad } })),
            )
        })
        .collect();
    (steps, skipped)
}

/// 区域在版本 rev 时的样子（命令层的 read_canvas，走回放缓存）。取不到（那时没有这块白板）就是空白板：
/// 预览画一块空的，不反复重取。截图也用它，和窗口里取预览是同一条路。
pub fn canvas_at(engine: &Engine, region: Id, rev: u64) -> Snapshot {
    let view = engine.exec("read_canvas", json!({ "canvas_id": region, "rev": rev }), &Ctx::new(Actor::User)).inspect_err(|e| eprintln!("read_canvas 失败：{e}")).ok();
    view.and_then(|v| crate::chat::preview::from_view(&v, rev)).unwrap_or(Snapshot { rev, ..Snapshot::default() })
}

/// 组件在那个版本时的样子（只读，走回放缓存）；那时还没有它就是 None。聊天里的进度卡取历史版本、整窗截图都走这里。
pub fn component_at(engine: &Engine, id: Id, rev: u64) -> Option<kb_domain::Component> {
    let v = engine.exec("read_component", json!({ "component_id": id, "rev": rev }), &Ctx::new(Actor::User)).inspect_err(|e| eprintln!("read_component 失败：{e}")).ok()?;
    serde_json::from_value(v).ok()
}

/// 放文件的那批 `attach`：落点先换算进鼠标下的框 into（和拖动松手同一份几何，kb-layout `space.rs`），
/// 在那个空间里从落点起往右排，前后两个之间空 `[space] pad`。根空间里按落点所在的区域放（同建卡）。
fn attach_steps(snap: &Snapshot, geometry: kb_layout::space::Geometry, files: &[(PathBuf, [f64; 2])], at: [f64; 2], here: Option<Id>, into: Option<Id>) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let start = spaces.convert(here, into, at);
    let mut x = start[0];
    let mut prev = None::<f64>;
    files
        .iter()
        .map(|(file, size)| {
            let w = size[0];
            if let Some(pw) = prev {
                x += pw / 2.0 + geometry.pad + w / 2.0;
            }
            prev = Some(w);
            let pos = [x, start[1]];
            let mut args = json!({ "file": file, "pos": pos, "size": size });
            match into {
                Some(f) => args["parent"] = json!(f),
                None => args["region"] = snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r)),
            }
            json!({ "name": "attach", "args": args })
        })
        .collect()
}

/// 选中的实例里真正被拖的那些：祖先（沿 `parent` 往上）也被选中的不算，它跟着框走。
/// 界面画拖动预览、松手发 `Shift` 都用这一份，否则框里的卡会被拽出框、预览里也位移两次。
pub fn lifted(snap: &Snapshot, ids: &std::collections::HashSet<Id>) -> std::collections::HashSet<Id> {
    let held = |id: &Id| kb_layout::space::ancestors(snap, *id).skip(1).any(|a| ids.contains(&a.id));
    ids.iter().filter(|id| !held(id)).copied().collect()
}

/// 拖动松手的那批 `move`：每个实例先换算到当前空间 here 加上位移（拖着的时候白板就是这么画的），
/// 再换算进落下的空间 into；into 和原来的父级不同就带 `parent`（拖进 / 拖出框）。
/// 位移按层换算不另写：第二层的卡换算回自己的框时自然除以比例。几何和命令层同一个函数（kb-layout `space.rs`）。
/// 卡 node（新建的是 batch 第 0 步的 "$0"，托盘拖上白板的是已有的卡 id）放在 here 空间的 pos：在框里就放进那个框，在根空间就放进 pos 落在的区域。
pub fn place_args(snap: &Snapshot, node: Value, pos: [f64; 2], here: Option<Id>, style: Option<String>) -> Value {
    match here {
        Some(f) => json!({ "node": node, "pos": pos, "parent": f, "style": style }),
        None => {
            let region = snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r));
            json!({ "node": node, "region": region, "pos": pos, "style": style })
        }
    }
}

/// "框"的 batch：建框（"$0"）、放在 ids 的正中（"$1" 是放好的实例）、ids 各自挪进去。
/// 挪进去的局部坐标就用它们在 here 空间里的位置：框的局部原点由排版按子项算（kb-layout），彼此的位置不变。
fn frame_steps(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], here: Option<Id>) -> Option<Vec<Value>> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let at: Vec<(Id, [f64; 2])> = snap.instances.iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, spaces.convert(i.parent, here, i.pos))).collect();
    let n = at.len() as f64;
    let mid = at.iter().fold([0.0, 0.0], |c, (_, p)| [c[0] + p[0] / n, c[1] + p[1] / n]);
    let moves = at.iter().map(|(id, p)| json!({ "name": "move", "args": { "instance": id, "pos": p, "parent": "$1" } }));
    let head = [json!({ "name": "create", "args": { "title": NEW_FRAME } }), json!({ "name": "place", "args": place_args(snap, json!("$0"), mid, here, None) })];
    (!at.is_empty()).then(|| head.into_iter().chain(moves).collect())
}

fn drop_moves(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], delta: [f64; 2], here: Option<Id>, into: Option<Id>) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let ids: std::collections::HashSet<&Id> = ids.iter().collect();
    snap.instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .map(|i| {
            let p = spaces.convert(i.parent, here, i.pos);
            let pos = spaces.convert(here, into, [p[0] + delta[0], p[1] + delta[1]]);
            let mut args = json!({ "instance": i.id, "pos": pos });
            if i.parent != into {
                args["parent"] = into.map_or_else(|| json!("root"), |f| json!(f));
            }
            json!({ "name": "move", "args": args })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_command::{Ctx, Engine};
    use kb_domain::{Actor, Id, Instance, RelationKind, Snapshot, Store};
    use serde_json::{json, Value};

    fn id(v: &Value, k: &str) -> Id {
        v[k].as_str().unwrap().parse().unwrap()
    }

    /// 同一块里接连打字的几次写回是一次撤销；中间夹了别的动作、换了块（join = false）就另起一组。
    #[test]
    fn typing_in_one_block_is_one_undo() {
        let mut h = super::History::default();
        h.typed("a".into(), false);
        h.typed("b".into(), true);
        h.typed("c".into(), true);
        assert_eq!(h.undo, vec![vec!["a", "b", "c"]]);
        h.typed("d".into(), false);
        h.record(vec!["move".into()]);
        h.typed("e".into(), true);
        assert_eq!(h.undo.len(), 4, "换块、别的动作之后不再并");
    }

    fn inst(s: &Snapshot, i: Id) -> Instance {
        s.instances.iter().find(|x| x.id == i).unwrap().clone()
    }

    /// 拖进框：松手后父级是那个框、位置是落点在框里的局部坐标，包含关系跟着加上；撤销一次全回去。
    #[test]
    fn drop_into_frame_then_undo() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-drop-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let geometry = settings.space.geometry();
        let e = Engine::new(vault.clone(), settings);
        let u = Ctx::new(Actor::User);
        let card = |title: &str, at: [f64; 2]| {
            let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
            (n, id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance"))
        };
        // 一个框（枢纽卡 + 一个子项）和根空间里一张散卡。
        let (g, gi) = card("框", [0.0, 0.0]);
        let (c, _) = card("子项", [0.0, 400.0]);
        e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
        let (x, xi) = card("散卡", [900.0, 0.0]);
        let before = vault.snapshot();
        let (frame, loose) = (inst(&before, gi), inst(&before, xi));

        // 拖到框中心右边一点松手（位移是根空间单位）。
        let at = [frame.pos[0] + 50.0, frame.pos[1]];
        let delta = [at[0] - loose.pos[0], at[1] - loose.pos[1]];
        let moves = super::drop_moves(&before, geometry, &[xi], delta, None, Some(gi));
        let out = e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let s = vault.snapshot();
        let moved = inst(&s, xi);
        assert_eq!(moved.parent, Some(gi), "拖进了框");
        let want = kb_layout::space::Spaces::of(&before, geometry).convert(None, Some(gi), at);
        assert!((moved.pos[0] - want[0]).abs() < 1e-6 && (moved.pos[1] - want[1]).abs() < 1e-6, "局部坐标 {:?}，应为 {want:?}", moved.pos);
        assert!(s.relations.iter().any(|r| r.from == g && r.to == x && r.kind == RelationKind::Contains), "框包含它");

        e.exec("undo", json!({ "op": out["op"] }), &u).unwrap();
        let s = vault.snapshot();
        assert_eq!(format!("{:?}", inst(&s, xi)), format!("{loose:?}"), "撤销后回到根空间原位");
        assert_eq!(s.relations.len(), before.relations.len());
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// 框和框里的卡一起选中拖动：只拖框，卡仍在框里、局部坐标不变；框挪到了落点。
    #[test]
    fn drag_frame_with_its_child_keeps_child_inside() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-lift-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let geometry = settings.space.geometry();
        let e = Engine::new(vault.clone(), settings);
        let u = Ctx::new(Actor::User);
        let card = |title: &str, at: [f64; 2]| {
            let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
            (n, id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance"))
        };
        let (g, gi) = card("框", [0.0, 0.0]);
        let (c, ci) = card("子项", [0.0, 400.0]);
        e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
        let before = vault.snapshot();
        let (frame, child) = (inst(&before, gi), inst(&before, ci));
        assert_eq!(child.parent, Some(gi));

        let picked: std::collections::HashSet<Id> = [gi, ci].into();
        let ids: Vec<Id> = super::lifted(&before, &picked).into_iter().collect();
        assert_eq!(ids, vec![gi], "只拖框");
        let moves = super::drop_moves(&before, geometry, &ids, [500.0, 0.0], None, None);
        e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let s = vault.snapshot();
        assert_eq!(inst(&s, ci).parent, Some(gi), "卡仍在框里");
        assert_eq!(inst(&s, ci).pos, child.pos, "框里的局部坐标不变");
        assert_eq!(inst(&s, gi).pos, [frame.pos[0] + 500.0, frame.pos[1]], "框挪到了落点");
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
