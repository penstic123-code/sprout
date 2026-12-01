//! 界面发出的写入：一个命令线程执行（UI 线程不写盘、不等写入，architecture.md 第 3 节）。
//! 用户在画布上的每个动作都翻译成命令层的命令（和 CLI、AI 走同一条路），由 kb-store 的写入线程落盘；
//! 结果经快照回来：每个请求做完都回一个 `Reply`，此时快照已经发布，界面据此丢掉乐观的临时状态。
//! 撤销 / 重做的历史也在这个线程里，按"一次动作"为单位；AI 的一整轮（`Record`）也作为一组记进来。
//! 聊天的读写（读历史、建会话、存密钥、换模型）也在这里做，界面线程不碰磁盘；AI 怎么接在 ai.rs。
//! kb-cli、kb-mcp 经本机管道转发来的命令调用（kb-bridge）也排进这个线程：和界面的动作一个队列、进同一份撤销历史，
//! 写完快照照常发布，界面马上看到。

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc::{self, RecvTimeoutError}}, thread};

/// 为异步 Read / Act 请求生成单调递增代际标签，供接收端丢弃过期回包。
pub fn next_tag() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

use kb_ai::TurnHandle;
use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Import, Message, Session, Snapshot, media};
use kb_scene::ui::Proposed;
use kb_theme::Theme;
use serde_json::{json, Value};

use crate::{ai::{Ai, AiInfo}, attach_files, board_steps as steps, organize_timer, settings::Settings, transfer::{self, Kind, Phase}};


pub enum Request {
    /// 拖动松手：这些实例各平移 delta（当前空间 here 的单位），落到空间 into（框的实例 id；None = 根空间）里，一次操作。
    /// into 和实例原来的父级不同就是拖进 / 拖出框（`move` 带 `parent`）。
    Shift { ids: Vec<Id>, delta: [f64; 2], here: Option<Id>, into: Option<Id> },
    /// 把白板上的实例拖进收集盒：只删实例、保留笔记，一次撤销可还原。
    Unplace(Vec<Id>),
    /// 在当前空间 here（None = 根空间）的位置 pos 建一张卡，放进空间 into（落点下最深的展开的框，没有就是 here）；
    /// kind 是功能名（None = 命令层的默认，普通卡；"text" = 自由文字）。style：新实例的样式覆盖文本（新建便签：卡面和颜色一步写好）。
    Create { pos: [f64; 2], here: Option<Id>, into: Option<Id>, kind: Option<&'static str>, style: Option<String> },
    /// 建一张不摆上白板的草稿（就在收集盒里）：沉浸空白纸（＋、Ctrl+Alt+N）。回 Drafted。
    Draft,
    /// 新建的卡（白板上建的、"＋"建的空白纸；笔记 id）结束了编辑：这时还是空的（标题、正文都空、上面没有笔迹）就删掉
    /// （命令层 delete，删除规则只有 notes::remove），并进建它的那次动作——建了又删等于没发生，撤销栈里不留一项（`History::fold`）。
    /// 空不空在这条线程上按此刻的快照看：排在它前面的写回（正文、标题）都已经写进去了。
    Discard(Id),
    /// 改标题并（可选）改尺寸：resize 把这个实例改成这么大（自由文字按新正文重算的高），和改字一个 batch、一次撤销。正文走 Rewrite。
    Patch { node: Id, title: Option<String>, resize: Option<(Id, [f64; 2])> },
    /// 编辑页写回改过的块：正文里 range 这段（应当还是 old）换成 new，走 patch。别处在这期间改了正文时的落点见 kb_domain::rewrite（改动不丢）。回 Rewrote。
    /// join：接着上一次写回算同一次撤销（同一块里连续打字）。
    Rewrite { node: Id, range: std::ops::Range<usize>, old: String, new: String, join: bool },
    /// 编辑页写回标题（走 patch）。join 同 Rewrite：接连改标题算同一次撤销。回 Rewrote。
    Retitle { node: Id, title: String, join: bool },
    /// 四角缩放松手：实例的新中心和新尺寸（它所在空间的局部坐标）。一次动作。
    Resize { inst: Id, pos: [f64; 2], size: [f64; 2] },
    /// 工具条「附件」钮选来、拖进来或粘贴来的文件直接放上当前白板（图片 / 音视频 / Markdown / PDF / CSV 表格 / 其他附件）。
    /// 第一个的中心在 at（当前空间 here 的坐标），其余往右依次排开；into 是目标框（None = 留在 here）。一个 batch，一次撤销。
    Attach { files: Vec<PathBuf>, at: [f64; 2], here: Option<Id>, into: Option<Id>, theme: Arc<Theme> },
    /// 编辑页插图（design/editor.md「插入图片」）：这些图片依次插进笔记 node，第一张在第 after 块后面（None = 接在最后），后面的接着排。
    /// 每张一步 `attach`（带 into），一个 batch，一次撤销；复制进 files/ 的文件撤销时留着。
    Insert { node: Id, files: Vec<PathBuf>, after: Option<usize> },
    /// Ctrl+V：在这条线程上读剪贴板（paste.rs），能放的文件回 Pasted，界面再发 Attach。
    Paste,
    Undo,
    Redo,
    /// AI 一轮改白板的操作 id：记成一次动作，Ctrl+Z 一下撤掉整轮。碰了演示板外面的卡就回 `AiChanged`（板上那条「AI 改了 N 张」）。
    Record(Vec<String>),
    /// 「AI 改了 N 张」的撤回：整轮撤掉（删掉的也回来）。它还在撤销栈顶 = 一次撤销；不在（之后又做过别的）就倒着撤这几条，
    /// 撤成的那几条记成一次新动作（撤回本身也能再撤销）。
    Revert(Vec<String>),
    /// 读会话和它的消息（None = 最近一个；打开程序时发这个，同时准备好 AI）。
    Open(Option<Id>),
    /// 发一句话；session 为 None（新对话）时先建会话，标题取这句话的开头。
    Say { session: Option<Id>, canvas: Option<Id>, text: String, picks: kb_ai::Picks },
    /// 存 API 密钥（Windows 凭据管理器），换模型（写进知识库的 settings.toml）；之后 AI 按新设置重建。
    SetKey(String),
    SetModel(kb_ai::Task, String),
    /// 换聊天走哪条路（API 密钥 / 本机 Claude Code）。
    SetBackend(kb_ai::ChatBackend),
    /// 每日整理的时刻（"HH:MM"，空 = 关），写进知识库的 settings.toml。
    SetOrganize(String),
    /// 聊天选中的几轮留成卡 / 做成白板（keep 命令的参数，intents.rs 拼好）。一次动作，可撤销。
    Keep(Value),
    /// 设置页的一项（字体、桌面、画笔；path 是表名一路下去到键，如 ["look", "style"]）写进知识库的 settings.toml，回 Look（重读后的设置）。
    SetLook(&'static [&'static str], toml::Value),
    /// 搜索（混合检索，只读）：结果回 Found。
    Search(String),
    /// 页面要的一个只读命令（闪卡页的 decks、deck_cards）：结果原样回 Read（命令名、回答、标签；失败是 Null）。
    /// 页面只经命令拿数据、自己解读回答（recall_page/data.rs），不在这里给每个只读命令各加一种请求。
    Read(&'static str, Value),
    /// 带代际标签的只读命令：回复原样带回 tag，避免旧会话 / 旧版本异步回包污染或越界。
    ReadTagged(&'static str, Value, u64),
    /// 把截图 PNG 字节存入 `files/` 后执行 `excerpt`（阅读页框选摘录真正截图）。
    ExcerptImage { name: String, png: Vec<u8>, args: Value },
    /// 页面要的一个写命令（闪卡复习的 review、改评前的 undo，收集盒的 place、undo、batch）：记成一次动作（可撤销），回答原样回 Read（失败是 Null）。
    Act(&'static str, Value),
    /// 带代际标签的写命令：回复原样带回 tag。
    ActTagged(&'static str, Value, u64),
    /// 个人页的数（只读）：`note_stats` 和 `usage_days` 两个命令的回答，回 Stats。
    Stats,
    /// 读到哪（design/reading.md 第 3 节）：带 (书, 页码) 就先记下；回全部读过的书（`Read("readings", [{book, position}])`，最近读的在前）。
    /// 单条写入，不进操作日志、不可撤销。
    Reading(Option<(Id, u32)>),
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
    /// 聊天面板拖出来的宽（逻辑像素）：写进设置 `[chat] width`。
    ChatWidth(f32),
    /// 自建页面的一下（user_page/）：update_page 的参数（建主页、加块、拿掉块）。一次动作，可撤销。
    Page(Value),
    /// 页面上松手的一下：拖着的那块和被它往下推的几块（组件 id、新中心、新大小，页面坐标），一个 batch 的 move，一次撤销。
    Blocks(Vec<(Id, [f64; 2], [f64; 2])>),
    Erase(Vec<Id>),
    /// 确认（true）或拒绝一条建议关系：from、to、关系类型。一次动作，可撤销。
    Restate { from: Id, to: Id, ty: String, confirm: bool },
    /// 连一条线、改线上的说明或删掉一条线（connect）：两头是卡（节点）id；ty 不写用默认类型；note 空串 = 清掉说明；remove = 删掉。一次动作，可撤销。
    Connect { from: Id, to: Id, ty: Option<String>, note: Option<String>, remove: bool },
    /// 浮条点的一下（颜色、卡面、边框、标题、字号、区域样式、封面）落到这些实例上，覆盖里别的键原样留下。按命令线程此刻的快照改（Restyle），
    /// 一个 batch 写完：一次动作，撤销一下全回去。覆盖文本解析不了的实例不改，回 Restyled 报几张没改。
    Restyle { ids: std::collections::HashSet<Id>, edit: kb_theme::PatchEdit },
    /// 白板封面选择本地图片：先导入到库内 files/，再把 `cover = "files/<名>"` 写进这些框实例的样式覆盖（一次撤销）。
    SetCover { ids: std::collections::HashSet<Id>, file: PathBuf },
    /// 闪卡卡包封面选择本地图片：导入到库内 files/，再把 `cover` 写进卡包笔记属性（一次撤销）。
    SetDeckCover { deck: Id, file: PathBuf },
    /// 视图里点了方框、或把卡拖进视图松手（design/views.md）：这些卡（节点 id）各写这些属性（属性名，frontmatter 写法的值）。
    /// 一个 batch 的 set_property，一次动作，可撤销。
    SetProps { nodes: Vec<Id>, props: Vec<(String, String)> },
    /// 把卡拖到视图里的一张卡上（目标树的节点、规划页的中期目标）：挂到它下面、断开旧的目标父级（reparent）。一次动作，可撤销。
    Reparent { nodes: Vec<Id>, to: Id },
    /// 白板工具条的"白板"：新建一个子白板放在这些实例的正中（here 空间的坐标，放进 into；ids 为空则放在 at），把它们挪进去。建、放、挪是一个 batch，一次撤销。
    Frame { ids: Vec<Id>, here: Option<Id>, into: Option<Id>, at: [f64; 2] },
    /// 演示板的"保留"（design/ai-demo.md）：变成主白板上的普通子白板，一次撤销。centre = 当前镜头中心（根空间坐标），板里的卡在主白板上都没有时的近点。
    KeepDemo { board: Id, centre: [f64; 2] },
    /// 演示板的"拿掉"：开这块板的那一轮还在撤销栈顶（且没改板外的卡）就撤销它，否则一次用户删除（demo_steps.rs `remove`），一次撤销拿回。
    RemoveDemo(Id),
    /// 弯一条线（bend）：at 是弦上的 [沿弦, 离弦]（kb_domain::Bend），None = 回到自动走线。一次动作，可撤销。
    Bend { from: Id, to: Id, ty: String, at: Option<[f32; 2]> },
    /// 确认整理留下的一条待确认（消息 id、第几块），记成一次撤销动作。
    Accept { message: Id, index: usize },
    /// 拒绝整理留下的一条待确认（同 Accept 的参数）。
    Decline { message: Id, index: usize },
    /// 整理线程跑完送回来的整轮操作 id（内部请求，界面不发）：记成一次动作，回 Sessions。
    Organized(Vec<String>),
    /// 「AI 改了 N 张」那一轮被撤出了撤销栈（`forget_turn` 发给自己），回 `AiChanged(None)`。
    TurnGone,
    /// kb-cli、kb-mcp 经管道转发来的一次命令调用（管道线程发的，界面不发）：执行后把回答交回管道线程，写入记成一次动作。
    /// 不回 Reply（不是界面的请求，不占 pending）；快照经 feed 照常通知界面。
    Remote(kb_bridge::Call, mpsc::Sender<Result<Value, String>>),
    /// 用户正在看什么变了（chat/looking.rs）：记着，回答转发来的 `board_summary`、`here` 用。没有回复。
    Viewing(kb_bridge::View),
    /// 界面此刻正拖着、正编辑的实例（room_button.rs，变了才发）：命令层 AI 排版时不挪它们。没有回复。
    Busy(std::collections::HashSet<Id>),
    /// 读取全部地图的镜头与排序状态（`map_state` 表），回 `Reply::MapViews`。
    MapViews,
    /// 写入一张地图的镜头与排序状态（不占 pending，无回复，不进撤销）。
    SetMapView(kb_domain::MapView),
    /// 导入之前先清点来源里有什么（kb-import `scan`，在自己的线程上；新的清点顶掉旧的，已经在导就不理）。
    /// 回 Done；先推一个"清点中"，数完推"等确认"（都是 `Reply::Transfer`）。
    Scan(Vec<PathBuf>),
    /// 导入：这些文件、文件夹（Obsidian 库）导进收集盒（kb-import，一次一个；已经在导就不再起）。批次由导入线程直接交给命令层（和整理线程同一种），
    /// 跑完它们的操作 id 经 `Transfer` 回来记成一次动作。回 Done，进度回 `Reply::Transfer`。
    Import(Vec<PathBuf>),
    /// 导出到库外的文件夹（design/export.md）：notes = Markdown + 附件，boards = JSON Canvas。只读库，不进撤销。回 Done。
    Export { dir: PathBuf, notes: bool, boards: bool },
    /// 停下导入（连同清点）或导出（停在当前批 / 当前单元之后）。回 Done。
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
    /// 新子白板的实例 id（失败为 None）；界面让它直接进改名。
    Framed(Option<Id>),
    /// 文件放上白板的结果：found = 一张也没新摆、因为拖来的那篇本来就在这块白板上（它的实例）；unread = 读不了、放不进的个数。
    Dropped { found: Option<Id>, unread: usize },
    /// 收集盒新纸的笔记 id（失败为 None）。
    Drafted(Option<Id>),
    /// 剪贴板里能放上白板的文件（图片数据已经存进 files/，这里是那一份的路径）。
    Pasted(Vec<PathBuf>),
    /// 一轮 AI 在演示板外面改了 n 张卡（turn_changes.rs）：被改的那几张地图（boards：`map_of`，None = 主地图；空 = 只有收集盒草稿，哪张都出）上出「AI 改了 N 张」，
    /// 撤回时把 ops 原样交回 `Revert`。聊天栏收着它（chat/mod.rs `reply`），开着别的页也不丢。
    /// None = 那一轮已不在撤销栈里（用户自己撤了），收起那条。
    AiChanged(Option<crate::turn_changes::Changed>),
    Done,
    /// 编辑页的一次写回做完了：ok = 写进库了；false 时界面把这次编辑重新记成没写回（草稿留着，停手后再写）。
    Rewrote { node: Id, ok: bool },
    /// 浮条改完：skipped 张卡的覆盖是手写的、解析不了，没有改。
    Restyled { skipped: usize },
    Opened { session: Option<Session>, messages: Vec<Message>, sessions: Vec<Session>, ai: Arc<AiInfo>, proposals: Vec<Proposed>, settings: Arc<Settings> },
    /// 会话列表和待确认的提议变了（后台整理跑完时主动推来的，不是哪个请求的回复，所以不占 pending）。
    Sessions(Vec<Session>, Vec<Proposed>),
    /// 确认、拒绝、撤销、重做之后从库里重读的待确认提议（整理会话里还没点的）。
    Proposals(Vec<Proposed>),
    /// 一轮开始了：界面每帧从 turn.events 取事件（不阻塞）。
    Turn { session: Session, turn: TurnHandle, canvas: Option<Id> },
    Ai(Arc<AiInfo>),
    /// 导入或导出的进度和结果（后台线程主动推来的，不是哪个请求的回复，所以不占 pending）。
    Transfer(Kind, Phase),
    /// SetLook 写完重读的设置：外壳按它换主题层（window.rs），设置页、白板的笔按它显示。
    Look(Arc<Settings>),
    /// 搜索结果：查询和各条（节点 id、标题、摘要）。
    Found(String, Vec<crate::search::Hit>, Vec<crate::search::ChatHit>),
    /// 只读命令 Read 的回答：命令名、回答（失败是 Null）。
    Read(&'static str, Value, u64),
    /// 个人页的数：`note_stats`、`usage_days` 的原样回答（读不到是 Null），由 me_data.rs 读成页面要的样子。
    Stats { notes: Value, usage: Value },
    /// 历史版本的白板（只含这一块）。
    Canvas { region: Id, rev: u64, snap: Snapshot },
    /// 历史版本的组件（那时还没有就是 None）。
    Component { id: Id, rev: u64, comp: Option<kb_domain::Component> },
    /// 全部地图的镜头与排序状态（`map_state` 表）。
    MapViews(Vec<kb_domain::MapView>),
    /// 请求没做成：一句话，外壳放进全局状态条（window.rs `reply`）。只替换本来回 Done 的请求。
    Failed(String),
}

impl Reply {
    /// 不是哪个界面请求的回复（后台线程、命令线程自己发给自己的请求带回来的）：不占 pending，也不换快照。
    /// 每个界面请求恰好回一个、占一格 pending；自发的请求（整理、导入导出进度、撤出撤销栈）的回复靠这里放过，不然 pending 下溢。
    pub fn is_push(&self) -> bool {
        matches!(self, Reply::Sessions(..) | Reply::Transfer(..) | Reply::AiChanged(None))
    }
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
            let mut w = Worker { engine, ai, vault, history: History::default(), timer: organize_timer::Timer::new(), back: back.clone(), jobs: Default::default(), view: Default::default(), failed: Default::default() };
            // 第一件事：收拾空间（旧库第一次打开是把有包含关系的卡收进各自的框；之后没有要动的就不写）。系统写入，用 run 不用 act：不进用户的撤销栈。
            // 放在命令线程上，打开知识库不用等它。
            w.run("settle", json!({}));
            // 固定系统页和模板对齐（模板后来加的块，旧库里的页面补上）：用 run 不用 act，是系统写入，不进撤销栈。
            for page in kb_domain::snapshot::SYSTEM_PAGES {
                w.run("update_page", json!({ "sync": page }));
            }
            // 每日整理的定时检查也在这里：等请求最多等到下一次看钟，每处理完一个请求或等到时刻都看一眼（按截止时刻，不靠超时）。
            // 整理本身在整理线程上跑（organize_timer.rs），期间请求照常处理；跑完它发 Organized 回来。
            loop {
                match rx.recv_timeout(w.timer.wait()) {
                    Ok(Request::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Request::Remote(call, back)) => w.remote(&call, back),
                    Ok(Request::Viewing(view)) => w.view = view,
                    Ok(Request::Busy(ids)) => w.engine.set_busy(ids),
                    Ok(Request::SetMapView(view)) => {
                        if let Err(e) = w.engine.store().set_map_view(&view) {
                            eprintln!("记不下地图镜头：{e}");
                        }
                    }
                    Ok(req) => {
                        let r = w.handle(req);
                        reply(w.noted(r));
                    }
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
    view: kb_bridge::View,
    /// 这个请求里失败的原因（`fail` 记下，`noted` 在请求只回 Done 时换成 `Reply::Failed`）：界面的状态条说一句，不只打日志。
    failed: std::cell::Cell<Option<String>>,
}

#[derive(Default)]
struct Jobs {
    import: Option<kb_import::Handle>,
    export: Option<kb_import::Handle>,
    /// 正在清点的那一次：置上就是不要结果了。
    scan: Option<Arc<AtomicBool>>,
}

impl Jobs {
    fn drop_scan(&mut self) {
        if let Some(stop) = self.scan.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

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
    /// 板上「AI 改了 N 张」那一轮的操作（`Changed::ops`）；它不在撤销栈里了（用户自己 Ctrl+Z 撤了）就该收起那条。
    turn: Vec<String>,
}

impl History {
    /// 删除 op 并进建卡的那组：最上面那组正是建这张卡的那一次（`created`），建了又删撤销起来什么也看不到，整组拿掉、删除也不记；
    /// 不是（中间又做过别的）就把删除照常记成一次，删了还能撤回来。两条操作都留在操作日志里。
    fn fold(&mut self, op: String, created: impl Fn(&str) -> bool) {
        if self.undo.last().is_some_and(|g| matches!(g.as_slice(), [c] if created(c))) {
            self.undo.pop();
            self.typing = false;
        } else {
            self.record(vec![op]);
        }
    }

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
        self.failed.take();
        match req {
            Request::Shift { ids, delta, here, into } => {
                self.batch(steps::drop_moves(&snap, self.engine.settings().space.geometry(), &ids, delta, here, into));
            }
            Request::Unplace(ids) => _ = self.act("unplace", json!({ "instances": ids })),
            Request::SetProps { nodes, props } => {
                self.batch(steps::set_props(&nodes, &props));
            }
            Request::Reparent { nodes, to } => {
                self.batch(steps::reparent(&nodes, to));
            }
            Request::Create { pos, here, into, kind, style } => return Reply::Created(self.create(&snap, pos, here, into, kind, style)),
            Request::Frame { ids, here, into, at } => {
                // 新框的实例 id 在 place 那一步（results[1]）：界面凭它让新白板直接进改名。
                let made = self.batch(steps::frame_steps(&snap, self.engine.settings().space.geometry(), &ids, here, into, at));
                return Reply::Framed(made.and_then(|o| o["results"][1]["instance"].as_str()?.parse().ok()));
            }
            Request::Discard(node) => self.discard(&snap, node),
            Request::KeepDemo { board, centre } => {
                let s = &self.engine.settings().space;
                self.batch(crate::demo_steps::keep(&snap, s.geometry(), s.pad, board, centre));
            }
            Request::RemoveDemo(board) => {
                // 开这块板的那一轮还在栈顶、而且那一轮没碰板外的卡，才整轮撤销；不然（后来的轮接着用这块板、那一轮还改了别的板）
                // 撤销会连带撤掉不相干的改动，就走一次用户删除，只拿掉这块板。
                let store = self.engine.store();
                let top = self.history.undo.last().is_some_and(|g| g.iter().any(|op| creates(store, op, board)) && crate::turn_changes::outside_demo(store, &snap, g).cards.is_empty());
                if top {
                    self.undo();
                } else {
                    self.batch(crate::demo_steps::remove(&snap, board));
                }
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Draft => return Reply::Drafted(self.act("create", json!({})).and_then(|o| o["id"].as_str()?.parse().ok())),
            Request::Patch { node, title, resize } => self.patch(&snap, node, title, resize),
            Request::Rewrite { node, range, old, new, join } => return Reply::Rewrote { node, ok: self.rewrite(&snap, node, range, &old, &new, join) },
            Request::Retitle { node, title, join } => return Reply::Rewrote { node, ok: self.typed("patch", json!({ "node": node, "title": title }), join) },
            Request::Resize { inst, pos, size } => _ = self.act("move", json!({ "instance": inst, "pos": pos, "size": size })),
            Request::Attach { files, at, here, into, theme } => {
                let spot = attach_files::Spot { at, here, into };
                let plan = attach_files::plan(&*self.engine.shared_store(), &snap, self.engine.settings().space.geometry(), files, &spot, &theme);
                if !plan.steps.is_empty() {
                    self.batch(plan.steps);
                }
                return Reply::Dropped { found: plan.found, unread: plan.unread };
            }
            Request::Insert { node, files, after } => {
                self.batch(steps::insert(node, &files, after));
            }
            Request::Paste => match crate::paste::take(self.engine.store(), &self.vault) {
                Ok(files) => return Reply::Pasted(files),
                Err(e) => self.fail(format!("读不了剪贴板：{e}")),
            },
            Request::Undo => {
                self.undo();
                self.forget_turn();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Redo => {
                self.redo();
                self.forget_turn();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Record(ops) => {
                let t = crate::turn_changes::outside_demo(self.engine.store(), &snap, &ops);
                self.record(ops.clone());
                if !t.cards.is_empty() {
                    self.history.turn = ops.clone();
                    return Reply::AiChanged(Some(crate::turn_changes::Changed { ops, n: t.cards.len(), boards: t.boards.into_iter().collect() }));
                }
            }
            Request::Revert(ops) => {
                self.revert(ops);
                self.forget_turn();
            }
            Request::TurnGone => return Reply::AiChanged(None),
            Request::Open(id) => {
                let (session, messages) = self.ai.open(id);
                return Reply::Opened { session, messages, sessions: self.ai.sessions(), ai: self.ai.info(), proposals: self.ai.proposals(), settings: self.ai.settings() };
            }
            Request::Say { session, canvas, text, picks } => match self.ai.say(session, canvas, text, picks) {
                Ok((session, turn)) => return Reply::Turn { session, turn, canvas },
                Err(e) => self.fail(format!("发不出去：{e}")),
            },
            Request::SetKey(key) => return Reply::Ai(self.ai.set_key(Some(&key))),
            Request::SetModel(task, m) => return Reply::Ai(self.ai.set_model(task, &m)),
            Request::SetBackend(b) => return Reply::Ai(self.ai.set_backend(b)),
            Request::SetOrganize(t) => return Reply::Ai(self.ai.set_organize(&t)),
            Request::SetLook(path, v) => return Reply::Look(self.ai.set_look(path, v)),
            Request::Search(q) => return Reply::Found(q.clone(), self.search(&q), self.search_chats(&q)),
            Request::Read(name, args) => return Reply::Read(name, self.run(name, args).unwrap_or_default(), 0),
            Request::ReadTagged(name, args, tag) => return Reply::Read(name, self.run(name, args).unwrap_or_default(), tag),
            Request::ExcerptImage { name, png, mut args } => match self.engine.store().import_file(Import::Bytes { name: &name, data: &png }) {
                Ok(imported) => {
                    if let Some(obj) = args.as_object_mut() {
                        obj.remove("text");
                        obj.insert("image".into(), json!(imported));
                    }
                    return Reply::Read("excerpt", self.act("excerpt", args).unwrap_or_default(), 0);
                }
                Err(e) => {
                    eprintln!("保存框选截图失败：{e}");
                    return Reply::Read("excerpt", Value::Null, 0);
                }
            },
            Request::Act(name, args) => return Reply::Read(name, self.act(name, args).unwrap_or_default(), 0),
            Request::ActTagged(name, args, tag) => return Reply::Read(name, self.act(name, args).unwrap_or_default(), tag),
            Request::Reading(mark) => {
                let store = self.engine.store();
                if let Some((book, page)) = mark
                    && let Err(e) = store.set_reading(book, &page.to_string())
                {
                    eprintln!("记不下读到哪：{e}");
                }
                let list = store.readings().inspect_err(|e| eprintln!("读不出读到哪：{e}")).unwrap_or_default();
                let list: Vec<Value> = list.into_iter().map(|(book, position)| json!({ "book": book, "position": position })).collect();
                return Reply::Read("readings", Value::Array(list), 0);
            }
            Request::MapViews => {
                let list = self.engine.store().map_views().inspect_err(|e| eprintln!("读不出地图镜头：{e}")).unwrap_or_default();
                return Reply::MapViews(list);
            }
            Request::SetMapView(_) => unreachable!("SetMapView 已在事件循环中直接处理"),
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
                _ = self.ai.set_look(&path, value);
            }
            Request::ChatWidth(w) => _ = self.ai.set_look(&["chat", "width"], toml::Value::Float(f64::from(w))),
            Request::Page(args) => _ = self.act("update_page", args),
            Request::Blocks(moves) => {
                self.batch(steps::blocks(&moves));
            }
            Request::Erase(ids) => _ = self.act("erase", json!({ "strokes": ids })),
            Request::Restate { from, to, ty, confirm } => {
                self.act(if confirm { "confirm_relation" } else { "reject_relation" }, json!({ "from": from, "to": to, "type": ty }));
            }
            Request::Connect { from, to, ty, note, remove } => {
                let mut args = json!({ "from": from, "to": to, "type": ty });
                if remove {
                    args["remove"] = json!(true);
                } else if let Some(note) = note {
                    args["note"] = json!(note);
                }
                self.act("connect", args);
            }
            Request::Restyle { ids, edit } => {
                let (list, skipped) = steps::restyle_steps(&snap, &ids, &edit);
                self.batch(list);
                return Reply::Restyled { skipped };
            }
            Request::SetCover { ids, file } => match self.engine.store().import_file(Import::Path(&file)) {
                Ok(imported) => {
                    let src = format!("{}/{imported}", media::FILES_DIR);
                    let portal_ids: Vec<Id> = ids.iter().copied().filter(|id| snap.components.get(id).is_some_and(|c| c.kind == kb_domain::portal::KIND)).collect();
                    if !portal_ids.is_empty() {
                        let list: Vec<Value> = portal_ids.into_iter().map(|id| json!({ "name": "update_portal", "args": { "component": id, "cover": src } })).collect();
                        self.batch(list);
                    } else {
                        let (list, skipped) = steps::restyle_steps(&snap, &ids, &kb_theme::PatchEdit::Cover(Some(src)));
                        self.batch(list);
                        return Reply::Restyled { skipped };
                    }
                }
                Err(e) => self.fail(format!("导入白板封面图片失败：{e}")),
            },
            Request::SetDeckCover { deck, file } => match self.engine.store().import_file(Import::Path(&file)) {
                Ok(imported) => {
                    let src = format!("{}/{imported}", media::FILES_DIR);
                    self.act("set_property", json!({ "node": deck, "key": "cover", "value": src }));
                }
                Err(e) => self.fail(format!("导入卡包封面图片失败：{e}")),
            },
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
            Request::Scan(sources) => self.scan(sources),
            Request::Import(sources) => {
                self.jobs.drop_scan();
                self.import(sources)
            }
            Request::Export { dir, notes, boards } => self.export(dir, notes, boards),
            Request::Stop(kind) => {
                if kind == Kind::Import {
                    self.jobs.drop_scan();
                }
                self.jobs.slot(kind).iter().for_each(kb_import::Handle::cancel)
            }
            Request::Transfer { kind, phase, ops } => {
                if !phase.running() {
                    // 线程发完最后一个事件就退出：这里放手，不等它。
                    *self.jobs.slot(kind) = None;
                }
                self.record(ops);
                return Reply::Transfer(kind, phase);
            }
            Request::Quit | Request::Remote(..) | Request::Viewing(_) | Request::Busy(_) => {}
        }
        Reply::Done
    }

    fn record(&mut self, ops: Vec<String>) {
        self.history.record(ops);
    }

    /// 清点来源（只读库外文件）：数完把"等确认"推给界面。
    fn scan(&mut self, sources: Vec<PathBuf>) {
        if self.jobs.import.is_some() || sources.is_empty() {
            return;
        }
        self.jobs.drop_scan();
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs.scan = Some(stop.clone());
        self.push(Kind::Import, Phase::Scanning);
        let back = self.back.clone();
        std::thread::spawn(move || {
            let stopped = || stop.load(Ordering::Relaxed);
            let counts = kb_import::scan(&sources, &stopped);
            if !stopped() {
                let phase = Phase::Confirm(Arc::new(transfer::Asked { sources, counts }));
                let _ = back.send(Request::Transfer { kind: Kind::Import, phase, ops: Vec::new() });
            }
        });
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
        let job = kb_import::Job { store: self.engine.shared_store(), sources, status: kb_domain::Status::Confirmed, settings };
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
        let answer = kb_bridge::answer(&self.engine, call, Some(&self.view));
        if let Some(op) = answer.op {
            self.record(vec![op]);
        }
        let _ = back.send(answer.reply);
    }

    /// 执行一个命令，返回它的结果；失败打印原因（界面还没有错误位置）。
    fn run(&self, name: &str, args: Value) -> Option<Value> {
        self.engine.exec(name, args, &Ctx::new(Actor::User)).inspect_err(|e| self.fail(format!("{name} 失败：{e}"))).ok()
    }

    /// 记下失败原因（日志照打）：请求若只回 Done，`noted` 把它换成 `Reply::Failed`，界面状态条说出来。
    fn fail(&self, msg: String) {
        eprintln!("{msg}");
        self.failed.set(Some(msg));
    }

    /// 请求做完要回的话：本来只回 Done、中途又失败过，就回 `Failed`；别的回复自带结果，失败留在日志里。
    fn noted(&self, r: Reply) -> Reply {
        match (self.failed.take(), r) {
            (Some(msg), Reply::Done) => Reply::Failed(msg),
            (_, r) => r,
        }
    }

    /// 一批步骤合成一次写入；没有步骤就不发（空 batch 命令层不收）。
    fn batch(&mut self, steps: Vec<Value>) -> Option<Value> {
        if steps.is_empty() { None } else { self.act("batch", json!({ "commands": steps })) }
    }

    /// 执行一次写入，成功就记成一次新动作（新动作让"重做"作废）。
    fn act(&mut self, name: &str, args: Value) -> Option<Value> {
        let out = self.run(name, args)?;
        if let Some(op) = out["op"].as_str() {
            self.record(vec![op.to_string()]);
        }
        Some(out)
    }

    /// 新卡结束编辑时还是空的：删掉，并进建它的那组（`History::fold`）。"建它的那次"= 那条操作里这张笔记从无到有。
    fn discard(&mut self, snap: &Snapshot, node: Id) {
        if !empty(snap, node) {
            return;
        }
        let Some(op) = self.run("delete", json!({ "nodes": [node] })).and_then(|o| o["op"].as_str().map(String::from)) else { return };
        let store = self.engine.store();
        self.history.fold(op, |c| creates(store, c, node));
    }

    /// 建卡 + 放到白板是一次操作（batch 里第二步用 "$0" 指第一步新建的节点）。
    /// 放进框 into 就跟框（区域跟框）；在根空间放进 pos 落在的区域（`Snapshot::region_at`；库里一块区域都没有就放 main）。返回新实例。
    fn create(&mut self, snap: &Snapshot, pos: [f64; 2], here: Option<Id>, into: Option<Id>, kind: Option<&str>, style: Option<String>) -> Option<Id> {
        let out = self.batch(steps::create(snap, self.engine.settings().space.geometry(), pos, here, into, kind, style))?;
        out["results"][1]["instance"].as_str()?.parse().ok()
    }

    fn search(&self, query: &str) -> Vec<crate::search::Hit> {
        crate::search::hits(&self.run("search", json!({ "query": query })).unwrap_or_default())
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
        let moves = steps::moves(force.run(&kb_layout::Input { nodes, edges, spacing }));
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
            Err(e) => self.fail(format!("整理布局作废（库在算的时候被改过，或者别的原因）：{e}")),
        }
    }

    /// 自由文字保存的第二步：同步标题、按文字重算高度（move 到原位、带 size），合成一个 batch。
    /// 紧跟在正文写回（`Rewrite`）之后，并进它那一组：一次保存一次撤销，不留"只撤了高度"的半步。
    fn patch(&mut self, snap: &Snapshot, node: Id, title: Option<String>, resize: Option<(Id, [f64; 2])>) {
        let steps = steps::patch(snap, node, title, resize);
        if steps.is_empty() {
            return;
        }
        if let Some(op) = self.run("batch", json!({ "commands": steps })).and_then(|o| o["op"].as_str().map(String::from)) {
            self.history.typed(op, true);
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
        self.typed("patch", json!({ "node": node, "body": next }), join)
    }

    /// 编辑页打字的一次写入（正文、标题）：记进撤销，join 时并进上一组（`History::typed`）。返回写进去没有。
    fn typed(&mut self, name: &str, args: Value, join: bool) -> bool {
        let Some(op) = self.run(name, args).and_then(|o| o["op"].as_str().map(String::from)) else { return false };
        self.history.typed(op, join);
        true
    }

    /// 撤销最近一次动作。
    fn undo(&mut self) {
        self.history.typing = false;
        if let Some(group) = self.history.undo.last().cloned() {
            self.undo_group(group);
        }
    }

    /// 「AI 改了 N 张」那一轮不在撤销栈里了：通知界面收起那条（自己发一个请求，回复走同一条路）。
    fn forget_turn(&mut self) {
        if !self.history.turn.is_empty() && !self.history.undo.contains(&self.history.turn) {
            self.history.turn.clear();
            let _ = self.back.send(Request::TurnGone);
        }
    }

    /// 整轮撤回（`Request::Revert`）：不一定在栈顶，别的动作之后照样整轮撤掉。
    fn revert(&mut self, ops: Vec<String>) {
        self.history.typing = false;
        self.undo_group(ops);
    }

    /// 撤销一组：整组合成一个操作（命令层 undo，一次事务）。整组撤不动（后来又被改过的对象不强撤，或最早的几条已归档）
    /// 就退成一条一条试，撤成的进重做栈，撤不动的留在撤销栈里原位——整轮 AI 撤了一半，剩下的既撤不动也做不回，所以不丢。
    fn undo_group(&mut self, group: Vec<String>) {
        let undone: Vec<String> = if self.run("undo", json!({ "ops": group })).is_some() {
            group.clone()
        } else {
            let done: Vec<String> = group.iter().rev().filter(|op| self.run("undo", json!({ "ops": [op] })).is_some()).cloned().collect();
            done.into_iter().rev().collect()
        };
        if let Some(at) = self.history.undo.iter().position(|g| *g == group) {
            let rest: Vec<String> = group.iter().filter(|op| !undone.contains(op)).cloned().collect();
            if rest.is_empty() {
                self.history.undo.remove(at);
            } else {
                self.history.undo[at] = rest;
            }
        }
        if !undone.is_empty() {
            self.history.redo.push(undone);
        }
    }

    /// 重做最近撤销的动作：整组合成一个新操作，成为新的一组；做不了（后来又改过同一个对象）整组留在重做栈里。
    fn redo(&mut self) {
        let Some(group) = self.history.redo.pop() else { return };
        match self.run("redo", json!({ "ops": group })).and_then(|o| o["op"].as_str().map(String::from)) {
            Some(op) => self.history.undo.push(vec![op]),
            None => self.history.redo.push(group),
        }
    }
}

/// 操作 op 是不是建出了笔记 node（那条操作里它从无到有）。
fn creates(store: &dyn kb_domain::Store, op: &str, node: Id) -> bool {
    let rec = store.op(op).ok().flatten();
    rec.is_some_and(|r| r.op.changes.iter().any(|c| matches!(c, kb_domain::Change::Note { before: None, after: Some(n) } if n.node.id == node)))
}

/// 新卡还是空的：标题、正文都空（附件是正文里的一行，正文空就没有），编辑页上、白板上它的卡上都没有笔迹。笔记不在了不算。
fn empty(snap: &Snapshot, node: Id) -> bool {
    let Some(n) = snap.nodes.get(&node) else { return false };
    let mine: Vec<Id> = snap.instances.iter().filter(|i| i.node == node).map(|i| i.id).collect();
    let inked = |s: &kb_domain::Stroke| s.page.as_ref().is_some_and(|p| p.note == node) || s.members.iter().any(|m| mine.contains(m));
    n.title.trim().is_empty() && n.body.trim().is_empty() && !snap.strokes.values().any(inked)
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

    /// 目录视图搬一批卡到子白板（board_steps.rs `gather_steps`）：都落到目标上、互不压着，一次撤销全回原处。
    #[test]
    fn gathering_cards_onto_a_board_is_one_undo() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-gather-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let e = Engine::new(vault.clone(), settings.clone());
        let u = Ctx::new(Actor::User);
        let card = |pos: [f64; 2]| {
            let out = e.exec("batch", json!({ "commands": crate::board_steps::create(&vault.snapshot(), settings.space.geometry(), pos, None, None, None, None) }), &u).unwrap();
            id(&out["results"][1], "instance")
        };
        let cards = [card([0.0, 0.0]), card([600.0, 0.0])];
        let steps = crate::board_steps::frame_steps(&vault.snapshot(), settings.space.geometry(), &[], None, None, [0.0, 900.0]);
        let out = e.exec("batch", json!({ "commands": steps }), &u).unwrap();
        let frame = id(&out["results"][1], "instance");
        let before = vault.snapshot().instances.clone();
        let to = kb_domain::board::Space::Frame { region: inst(&vault.snapshot(), frame).region, frame };
        // 一张还没上板的卡（"导入的资料"里勾的）：摆上去，和挪过来的互不压着。
        let loose = id(&e.exec("create", json!({ "title": "还没上板" }), &u).unwrap(), "id");
        let steps = crate::board_steps::gather_steps(&vault.snapshot(), &settings, &cards.into_iter().chain([frame]).collect(), &[loose], to);
        assert_eq!(steps.len(), 3, "目标框自己不挪");
        let out = e.exec("batch", json!({ "commands": steps }), &u).unwrap();
        let moved = vault.snapshot();
        assert!(cards.iter().all(|c| inst(&moved, *c).parent == Some(frame)));
        assert_ne!(inst(&moved, cards[0]).pos, inst(&moved, cards[1]).pos);
        let placed = moved.instances.iter().find(|i| i.node == loose).expect("摆上去了");
        assert!(placed.parent == Some(frame) && cards.iter().all(|c| inst(&moved, *c).pos != placed.pos));
        e.exec("undo", json!({ "ops": [out["op"]] }), &u).unwrap();
        assert_eq!(vault.snapshot().instances, before);
    }

    /// 新建的卡没写就删（Discard）：卡没了，撤销栈里"建"那一项也拿掉（不留一项撤了看不见变化的）；
    /// 建完又做过别的动作时，删除照常记一项，撤销能把卡找回来。空标题命令层收。
    #[test]
    fn discarded_new_card_leaves_no_undo() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-discard-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let geometry = settings.space.geometry();
        let e = Engine::new(vault.clone(), settings);
        let u = Ctx::new(Actor::User);
        let mut h = super::History::default();
        let make = |h: &mut super::History| {
            let out = e.exec("batch", json!({ "commands": crate::board_steps::create(&vault.snapshot(), geometry, [0.0, 0.0], None, None, None, None) }), &u).unwrap();
            h.record(vec![out["op"].as_str().unwrap().to_string()]);
            id(&out["results"][1], "instance")
        };
        let discard = |h: &mut super::History, i: Id| {
            let node = inst(&vault.snapshot(), i).node;
            let op = e.exec("delete", json!({ "nodes": [node] }), &u).unwrap()["op"].as_str().unwrap().to_string();
            h.fold(op, |c| super::creates(e.store(), c, node));
        };
        let a = make(&mut h);
        assert_eq!(vault.snapshot().nodes[&inst(&vault.snapshot(), a).node].title, "", "新卡标题是空的");
        assert!(super::empty(&vault.snapshot(), inst(&vault.snapshot(), a).node), "新卡是空的");
        discard(&mut h, a);
        assert!(vault.snapshot().instances.is_empty(), "空卡删掉了");
        assert!(h.undo.is_empty(), "建了又删不留撤销项");
        let b = make(&mut h);
        h.record(vec!["别的动作".into()]);
        discard(&mut h, b);
        assert_eq!(h.undo.len(), 3, "中间夹了别的动作：删除另记一项");
        // "＋"建的空白纸（不摆上白板的草稿）：同一条规则，写了字就不算空。
        let out = e.exec("create", json!({}), &u).unwrap();
        let (draft, op) = (id(&out, "id"), out["op"].as_str().unwrap().to_string());
        h.record(vec![op]);
        assert!(super::empty(&vault.snapshot(), draft));
        let gone = e.exec("delete", json!({ "nodes": [draft] }), &u).unwrap()["op"].as_str().unwrap().to_string();
        h.fold(gone, |c| super::creates(e.store(), c, draft));
        assert!(!vault.snapshot().nodes.contains_key(&draft) && h.undo.len() == 3, "空白纸删掉了、不留撤销项");
        // 清标题：用户写空串清掉，AI 写空串不改。
        let n = id(&e.exec("create", json!({ "title": "有名字" }), &u).unwrap(), "id");
        assert!(e.exec("patch", json!({ "node": n, "title": "" }), &Ctx::new(Actor::Ai)).is_err() && vault.snapshot().nodes[&n].title == "有名字", "AI 的空串不改");
        e.exec("patch", json!({ "node": n, "title": "" }), &u).unwrap();
        assert_eq!(vault.snapshot().nodes[&n].title, "", "用户清掉标题");
        std::fs::remove_dir_all(&dir).ok();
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

        // 从外面拖进框：落在松手处的世界坐标，不被弹飞到另一头，原框内子项世界位置不动。
        let at = [frame.pos[0] + 50.0, frame.pos[1]];
        let delta = [at[0] - loose.pos[0], at[1] - loose.pos[1]];
        let moves = crate::board_steps::drop_moves(&before, geometry, &[xi], delta, None, Some(gi));
        let out = e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let s = vault.snapshot();
        let moved = inst(&s, xi);
        assert_eq!(moved.parent, Some(gi), "拖进了框");
        let landed = kb_layout::space::Spaces::of(&s, geometry).convert(Some(gi), None, moved.pos);
        assert!((landed[0] - at[0]).abs() < 1e-6 && (landed[1] - at[1]).abs() < 1e-6, "世界坐标 {:?}，应落在松手处 {at:?}", landed);
        assert!(s.relations.iter().any(|r| r.from == g && r.to == x && r.kind == RelationKind::Contains), "框包含它");

        e.exec("undo", json!({ "ops": [out["op"]] }), &u).unwrap();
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
        let ids: Vec<Id> = crate::board_steps::lifted(&before, &picked).into_iter().collect();
        assert_eq!(ids, vec![gi], "只拖框");
        let moves = crate::board_steps::drop_moves(&before, geometry, &ids, [500.0, 0.0], None, None);
        e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let s = vault.snapshot();
        assert_eq!(inst(&s, ci).parent, Some(gi), "卡仍在框里");
        assert_eq!(inst(&s, ci).pos, child.pos, "框里的局部坐标不变");
        assert_eq!(inst(&s, gi).pos, [frame.pos[0] + 500.0, frame.pos[1]], "框挪到了落点");
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 拖起一张卡就放到最上面：z 和位置同一步写，一次撤销一起回去（design/map.md R5）。
    #[test]
    fn drag_puts_card_on_top_in_one_undo() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-drag-top-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let geometry = settings.space.geometry();
        let e = Engine::new(vault.clone(), settings);
        let u = Ctx::new(Actor::User);
        let card = |title: &str, at: [f64; 2]| {
            let n = id(&e.exec("create", json!({ "title": title, "body": title, "status": "confirmed" }), &u).unwrap(), "id");
            id(&e.exec("place", json!({ "node": n.to_string(), "pos": at }), &u).unwrap(), "instance")
        };
        let (under, _over) = (card("下", [0.0, 0.0]), card("上", [40.0, 0.0]));
        let before = vault.snapshot();
        let moves = crate::board_steps::drop_moves(&before, geometry, &[under], [10.0, 0.0], None, None);
        let done = e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let after = vault.snapshot();
        assert_eq!(inst(&after, under).z, Some(1.0), "松手后盖在另一张上面");
        e.exec("undo", json!({ "ops": [done["op"].as_str().unwrap()] }), &u).unwrap();
        let back = inst(&vault.snapshot(), under);
        assert_eq!((back.z, back.pos), (None, inst(&before, under).pos), "一次撤销，位置和层次一起回去");
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 框里拖一张卡：落在松手的地方，框里别的卡在白板上一点不动（框的中心跟着子项变，nest.rs 第 5 条补回去）。
    #[test]
    fn drag_inside_frame_lands_and_siblings_stay() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-inside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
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
        let kids: Vec<(Id, Id)> = (0..2).map(|k| card(&format!("子{k}"), [k as f64 * 400.0, 2000.0])).collect();
        for (c, _) in &kids {
            e.exec("connect", json!({ "from": g.to_string(), "to": c.to_string(), "type": "child" }), &u).unwrap();
        }
        let before = vault.snapshot();
        let world = |s: &Snapshot, i: Id| kb_layout::space::Spaces::of(s, geometry).convert(Some(gi), None, inst(s, i).pos);
        let (a, b) = (kids[0].1, kids[1].1);
        let (a0, b0) = (world(&before, a), world(&before, b));
        let moves = crate::board_steps::drop_moves(&before, geometry, &[b], [700.0, 300.0], None, Some(gi));
        e.exec("batch", json!({ "commands": moves }), &u).unwrap();
        let s = vault.snapshot();
        let (a1, b1) = (world(&s, a), world(&s, b));
        assert!((a1[0] - a0[0]).abs() < 1e-6 && (a1[1] - a0[1]).abs() < 1e-6, "没拖的卡不动：{a0:?} → {a1:?}");
        assert!((b1[0] - b0[0] - 700.0).abs() < 1e-6 && (b1[1] - b0[1] - 300.0).abs() < 1e-6, "拖的卡落在松手处：{b0:?} → {b1:?}");
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 新建（双击空白、便签、文字）在演示库上真的建得出来：普通卡不带 kind 也过命令层；落进框的放进那个框。
    #[test]
    fn create_card_sticky_and_into_frame() {
        let dir = std::env::temp_dir().join(format!("kb-app-test-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let settings = kb_command::Settings::load(None).unwrap();
        let geometry = settings.space.geometry();
        let e = Engine::new(vault.clone(), settings);
        crate::demo::seed(&e);
        let u = Ctx::new(Actor::User);
        let s = vault.snapshot();
        let frame = s.instances.iter().find(|i| s.instances.iter().any(|c| c.parent == Some(i.id))).map(|i| i.id).unwrap();
        let sticky = Some("face = \"sticky\"".to_string());
        for (kind, into, style) in [(None, None, None), (Some("text"), None, None), (None, None, sticky), (None, Some(frame), None)] {
            let s = vault.snapshot();
            let steps = crate::board_steps::create(&s, geometry, [100.0, 100.0], None, into, kind, style);
            let out = e.exec("batch", json!({ "commands": steps }), &u).unwrap_or_else(|err| panic!("{kind:?} {into:?}：{err}"));
            let made = id(&out["results"][1], "instance");
            assert_eq!(inst(&vault.snapshot(), made).parent, into, "放进了落点下的框");
        }
        drop(e);
        drop(vault);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 一轮 AI 是一次撤销（design/ai-demo.md「撤销」）：假模型一轮里开演示板摆一张用户的卡（demo_step）、挪那张卡、删另一张用户的卡；
    /// 这一轮结束发的 `Action` 经 `Request::Record` 进命令线程的撤销历史，回「AI 改了 2 张」（板里的不算）；一次 Undo 整轮回去，删掉的也回来。
    /// 重做以后又做了别的动作，「撤回」（`Revert`）照样整轮撤掉，撤回本身记成一次撤销。
    #[test]
    fn ai_turn_is_one_undo_and_revert() {
        use std::sync::atomic::AtomicBool;
        use kb_ai::{providers::{call, text, Fake}, Chat, SessionEvent};
        let dir = std::env::temp_dir().join(format!("kb-app-test-aiturn-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let vault = Arc::new(kb_store::Vault::open(&dir).unwrap());
        let e = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load(None).unwrap()));
        let u = Ctx::new(Actor::User);
        let place = |t: &str, x: f64| {
            let n = id(&e.exec("create", json!({ "title": t }), &u).unwrap(), "id");
            (n, id(&e.exec("place", json!({ "node": n, "region": "main", "pos": [x, 0.0] }), &u).unwrap(), "instance"))
        };
        let ((a, ai), (b, _)) = (place("甲", 0.0), place("乙", 400.0));
        let script = vec![
            vec![
                text("讲一下。"),
                call("s", "demo_step", json!({ "title": "第一步", "cards": [a] })),
                call("m", "move", json!({ "instance": ai, "pos": [120.0, 60.0] })),
                call("d", "delete", json!({ "nodes": [b] })),
            ],
            vec![text("好了。")],
        ];
        let settings = kb_ai::Settings::load(Some(&dir)).unwrap();
        let chat = Chat::new(e.clone(), Arc::new(Fake::new(script)), Arc::new(Fake::new(vec![])), &settings).unwrap();
        let session = chat.new_session("测试").unwrap();
        let mut record = None;
        chat.run(session, None, "讲讲", &AtomicBool::new(false), &mut |ev| {
            // 同 chat/mod.rs `poll`：这一轮的 Action 原样变成 Record。
            if let SessionEvent::Action(ops) = ev {
                record = Some(super::Request::Record(ops));
            }
        });
        let state = |s: &Snapshot| (s.nodes.contains_key(&b), inst(s, ai).pos, s.nodes.values().any(kb_domain::demo::is_demo));
        assert_eq!(state(&vault.snapshot()), (false, [120.0, 60.0], true), "这一轮的三件事都做了");
        let (tx, _rx) = std::sync::mpsc::channel();
        let brain = crate::ai::Ai::new(e.clone(), dir.clone(), Arc::new(|| {}));
        let mut w = super::Worker { engine: e.clone(), ai: brain, vault: dir.clone(), history: super::History::default(), timer: crate::organize_timer::Timer::new(), back: tx, jobs: Default::default(), view: Default::default(), failed: Default::default() };
        match w.handle(record.expect("这一轮改了白板，发了 Action")) {
            super::Reply::AiChanged(Some(c)) => assert_eq!((c.n, c.boards), (2, vec![None]), "挪的甲、删的乙，都在根空间；演示板和板里的实例不算"),
            _ => panic!("碰了用户的卡要回 AiChanged"),
        }
        assert_eq!(w.history.undo.len(), 1, "整轮一组");
        let rev = vault.snapshot().rev;
        w.handle(super::Request::Undo);
        assert_eq!(state(&vault.snapshot()), (true, [0.0, 0.0], false), "一次撤销整轮回去：乙回来、甲回原位、演示板没了");
        assert_eq!(vault.snapshot().rev, rev + 1, "整轮撤销在操作日志里只是一个操作");
        // 重做后又做了别的（建一张草稿），撤回照样整轮撤掉，草稿留着。
        w.handle(super::Request::Redo);
        let redone = w.history.undo.last().cloned().unwrap();
        assert_eq!(state(&vault.snapshot()), (false, [120.0, 60.0], true), "重做整轮");
        w.handle(super::Request::Draft);
        w.handle(super::Request::Revert(redone));
        assert_eq!(state(&vault.snapshot()), (true, [0.0, 0.0], false), "撤回整轮，删掉的回来");
        assert_eq!((w.history.undo.len(), w.history.redo.len()), (1, 1), "撤销栈只剩草稿；撤回的整轮进重做栈，还能做回来");
        drop((w, chat));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 自发请求（撤出撤销栈、整理、导入导出进度）的回复不占 pending；界面请求的回复占。下溢会让快照永远换不上。
    #[test]
    fn push_replies_skip_pending() {
        assert!(super::Reply::AiChanged(None).is_push());
        assert!(!super::Reply::Done.is_push());
        assert!(!super::Reply::Failed("x".into()).is_push());
    }
}
