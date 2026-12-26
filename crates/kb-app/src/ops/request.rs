//! 界面和命令线程之间的两种信：`Request`（界面发来的写入、读取、聊天与导入导出请求）和 `Reply`（每个请求做完回的一句）。

use std::{path::PathBuf, sync::{Arc, mpsc}};

use kb_ai::TurnHandle;
use kb_domain::{Id, Message, Session, Snapshot};
use kb_theme::Theme;
use kb_scene::ui::Proposed;
use serde_json::Value;

use crate::{ai::AiInfo, settings::Settings, transfer::{Kind, Phase}};

pub enum Request {
    Picture { node: Id, body: String, block: usize, edit: super::PictureEdit },
    /// 只撤销点中的回执，不能回退后续编辑。
    UndoSaved(String),
    /// 拖动松手：这些实例各平移 delta（当前空间 here 的单位），落到空间 into（框的实例 id；None = 根空间）里，一次操作。
    /// into 和实例原来的父级不同就是拖进 / 拖出框（`move` 带 `parent`）。
    Shift { ids: Vec<Id>, delta: [f64; 2], here: Option<Id>, into: Option<Id> },
    /// 把白板上的实例拖进收集盒：只删实例、保留笔记，一次撤销可还原。
    Unplace(Vec<Id>),
    Deliver { nodes: Vec<Id>, to: super::Destination },
    /// 在当前空间 here（None = 根空间）的位置 pos 建一张卡，放进空间 into（落点下最深的展开的框，没有就是 here）；
    /// kind 是功能名（None = 命令层的默认，普通卡；"text" = 自由文字）。style：新实例的样式覆盖文本。
    /// title/body/from 可选：带上则一步写好内容或从起点节点连线；enter_edit 控制建完是否进入卡内编辑。
    Create {
        pos: [f64; 2],
        here: Option<Id>,
        into: Option<Id>,
        kind: Option<&'static str>,
        style: Option<String>,
        title: Option<String>,
        body: Option<String>,
        from: Option<Id>,
        enter_edit: bool,
    },
    /// 新建的卡（白板上建的；笔记 id）结束了编辑：这时还是空的（标题、正文都空、上面没有笔迹）就删掉
    /// （命令层 delete，删除规则只有 notes::remove），并进建它的那次动作——建了又删等于没发生，撤销栈里不留一项（`History::fold`）。
    /// 空不空在这条线程上按此刻的快照看：排在它前面的写回（正文、标题）都已经写进去了。
    Discard(Id),
    /// 自由文字的标题同步成正文第一行，并进前面那次正文写回（Rewrite）的撤销。高不写，跟着字现量。
    FreeTitle { node: Id, title: String },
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
    Paste(Option<[f64; 2]>),
    CopyPhoto(String, crate::paste::ImageStamp, crate::paste::ImageIntent),
    CopyCrop(Vec<u8>, crate::paste::ImageIntent),
    PastePhoto(crate::paste::ImageStamp, Vec<Id>, f64, Option<[f64; 2]>),
    /// 全局速记小窗的 Ctrl+V：在命令线程读剪贴板图片或文件列表，回 `QuickPasted`（不落到主窗口白板上）。
    QuickPaste,
    /// 全局速记小窗写完提交：把文字（首行标题、余下正文）与附上的文件存成一张卡，target 为 None 落进收集盒，否则自动排进目标白板（一次撤销）。
    QuickSave { text: String, files: Vec<PathBuf>, target: Option<String> },
    /// 聊天与闪卡页共用的待收卡操作，确认写入以后才通知。
    DecideCards { nodes: Vec<Id>, accept: bool },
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
    /// 往哪块白板写、概要写哪块都在 picks.target 里（星芒片，chat/target.rs），只有这一处。
    Say { session: Option<Id>, text: String, picks: kb_ai::Picks },
    /// 存 API 密钥（Windows 凭据管理器），换模型（写进知识库的 settings.toml）；之后 AI 按新设置重建。
    SetKey(String),
    SetModel(kb_ai::Task, String),
    /// 聊天的强度（低 / 中 / 高，各连接怎么传见 chat-ai.md「连接」）。
    SetEffort(String),
    /// 换 AI 走哪条连接（Claude 密钥 / 本机 Claude Code / 本机 Codex），聊天和整理共用。
    SetBackend(kb_ai::ChatBackend),
    /// 内部：后台查完本机 CLI 登没登录（Claude Code、Codex、Gemini CLI），命令线程按它重挑连接（ai.rs `set_logins`）。
    Logins([kb_ai::State; kb_ai::Local::COUNT]),
    /// 内部：本机管道没开成（`Ops::spawn`），命令线程把本机 CLI 连接标成有问题。
    NoPipe,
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
    /// 标签（0 = 没有）原样带回：页面靠它认出并丢掉旧会话 / 旧版本异步回来的包。不带标签的用 `Request::read`。
    Read(&'static str, Value, u64),
    /// 把截图 PNG 字节存入 `files/` 后执行 `excerpt`（阅读页框选摘录真正截图）。
    ExcerptImage { name: String, png: Vec<u8>, args: Value, tag: u64 },
    /// 页面要的一个写命令（闪卡复习的 review、改评前的 undo，收集盒的 place、undo、batch）：记成一次动作（可撤销），回答原样回 Read（失败是 Null）。
    /// 标签同 Read（0 = 没有）。不带标签的用 `Request::act`。
    Act(&'static str, Value, u64),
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
    /// 聊天回话里 `[[#n]]` 的短编号换成长 id（chat/links.rs）：结果回 LongIds。
    LongIds(Vec<u32>),
    /// 抬笔后的一条笔迹（draw）、橡皮擦这一笔擦掉的（erase）：各一次动作，可撤销。
    /// draw 命令的参数（sketch.rs 抬笔时拼好）。
    Draw(Value),
    /// 改设置 `[pen]` 下的一项（画笔小纸的粗细、透明度、橡皮擦、收藏、最近用色，pen.rs）：路径和值。
    Pen(Vec<String>, toml::Value),
    /// 聊天面板拖出来的宽（逻辑像素）：写进设置 `[chat] width`。
    ChatWidth(f32),
    /// 阅读页「选中即摘」开关（写 `[reader] pick`）。
    ReadPick(bool),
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
    /// 聊天栏状态行的「现在整理」：不等到点，下一次看钟就起一轮（没有在跑的才起）。
    OrganizeNow,
    /// 整理钮的小面板里点了「停止」：正在跑的整理在当前一步停下，已做的照常记成一次动作。
    OrganizeStop,
    /// 聊天 AI 的 `organize` 命令要起整理（`organize_gate.rs` 发的，界面不发）：走和 OrganizeNow 同一条路，不回 Reply（回答已由入口当场给了）。
    StartOrganize,
    /// 「AI 改了 N 张」那一轮被撤出了撤销栈（`forget_turn` 发给自己），回 `AiChanged(None)`。
    TurnGone,
    /// kb-cli、kb-mcp 经管道转发来的一次命令调用（管道线程发的，界面不发）：执行后把回答交回管道线程，写入记成一次动作。
    /// 不回 Reply（不是界面的请求，没有票号）；快照经 feed 照常通知界面。
    Remote(kb_bridge::Call, mpsc::Sender<Result<Value, String>>),
    /// 用户正在看什么变了（chat/looking.rs）：记着，回答转发来的 `board_summary`、`here` 用。没有回复。
    Viewing(kb_bridge::View),
    /// 界面此刻正拖着、正编辑的实例（room_button.rs，变了才发）：命令层 AI 排版时不挪它们。没有回复。
    Busy(std::collections::HashSet<Id>),
    /// 读取全部地图的镜头与排序状态（`map_state` 表），回 `Reply::MapViews`。
    MapViews,
    /// 写入一张地图的镜头与排序状态（`Outbox::tell` 发，无回复，不进撤销）。
    SetMapView(kb_domain::MapView),
    /// 导入之前先清点来源里有什么（kb-import `scan`，在自己的线程上；新的清点顶掉旧的，已经在导就不理）。
    /// 回 Done；先推一个"清点中"，数完推"等确认"（都是 `Reply::Transfer`）。
    Scan(Vec<PathBuf>),
    /// 导入：这些文件、文件夹（Obsidian 库）导进收集盒（kb-import，一次一个；已经在导就不再起）。批次由导入线程直接交给命令层（和整理线程同一种），
    /// 跑完它们的操作 id 经 `Transfer` 回来记成一次动作。回 Done，进度回 `Reply::Transfer`。
    Import(Vec<PathBuf>),
    /// 导出到库外的文件夹（design/export.md）：notes = Markdown + 附件，boards = JSON Canvas。只读库，不进撤销。回 Done。
    Export { dir: PathBuf, notes: bool, boards: bool },
    /// 备份到这个文件夹（文件名由日期时间定）；做完在状态条说"已备份"。后台线程，回 Done。
    Backup(PathBuf),
    /// 从这个备份恢复成它旁边的新文件夹，做完换到那个库（`Reply::Restored`）。回 Done。
    Restore(PathBuf),
    /// 后台线程排回自己队列的一个现成的推送回复（备份、恢复的进展）：原样回（没有票号）。
    Push(Reply),
    /// 停下导入（连同清点）或导出（停在当前批 / 当前单元之后）。回 Done。
    Stop(Kind),
    /// 导入、导出线程送回来的进度和结果（内部请求，界面不发）：导入做完时 ops 记成一次动作。回 Transfer。
    Transfer { kind: Kind, phase: Phase, ops: Vec<String> },
    /// 关窗口时 Ops 的 drop 发的：命令线程退出（不回复）。
    Quit,
}

impl Request {
    pub fn read(name: &'static str, args: Value) -> Request {
        Request::Read(name, args, 0)
    }

    pub fn act(name: &'static str, args: Value) -> Request {
        Request::Act(name, args, 0)
    }

    /// 确认（`accept`）或拒绝整理留下的一条待确认（消息 id、第几块）：聊天栏的按钮和白板的虚线框都发这个。
    pub fn resolve((message, index): (Id, usize), accept: bool) -> Request {
        if accept { Request::Accept { message, index } } else { Request::Decline { message, index } }
    }
}

pub enum Reply {
    Saved(crate::notice::Receipt),
    /// 新卡片的实例 id（失败为 None）及是否自动进入编辑。
    Created { inst: Option<Id>, enter_edit: bool },
    /// 新子白板的实例 id（失败为 None）；界面让它直接进改名。
    Framed(Option<Id>),
    /// 文件放上白板的结果：found = 一张也没新摆、因为拖来的那篇本来就在这块白板上（它的实例）；unread = 读不了、放不进的个数。
    Dropped { found: Option<Id>, unread: usize },
    /// 剪贴板里能放上白板的文件（图片数据已经存进 files/，这里是那一份的路径）。
    Pasted(Vec<PathBuf>),
    /// 剪贴板里的纯文本 / URL 经解析后回传给白板落成一张即时卡片。
    PastedText { title: String, body: String, pos: Option<[f64; 2]> },
    /// 全局速记小窗粘贴来的图片或文件列表（归副窗收，不给主白板）。
    QuickPasted(Vec<PathBuf>),
    QuickRetry { message: String, text: String, files: Vec<PathBuf>, target: Option<String> },
    /// 一轮 AI 在演示板外面改了 n 张卡（turn_changes.rs）：被改的那几张地图（boards：`map_of`，None = 主地图；空 = 只有收集盒草稿，哪张都出）上出「AI 改了 N 张」，
    /// 撤回时把 ops 原样交回 `Revert`。聊天栏收着它（chat/mod.rs `reply`），开着别的页也不丢。
    /// None = 那一轮已不在撤销栈里（用户自己撤了），收起那条。
    AiChanged(Option<crate::turn_changes::Changed>),
    Done,
    /// 编辑页的一次写回做完了：ok = 写进库了；false 时界面把这次编辑重新记成没写回（草稿留着，停手后再写）。
    Rewrote { node: Id, ok: bool },
    /// 浮条改完：skipped 张卡的覆盖是手写的、解析不了，没有改。
    Restyled { skipped: usize },
    Opened { session: Option<Session>, messages: Vec<Message>, sessions: Vec<Session>, ai: Arc<AiInfo>, proposals: Vec<Proposed>, settings: Arc<Settings>, undone: Vec<Id> },
    /// 会话列表和待确认的提议变了（后台整理跑完时主动推来的，不是哪个界面请求的回复，没有票号）。
    Sessions(Vec<Session>, Vec<Proposed>),
    /// 确认、拒绝、撤销、重做之后从库里重读的待确认提议（整理会话里还没点的）。
    Proposals(Vec<Proposed>),
    /// 一轮开始了：界面每帧从 turn.events 取事件（不阻塞）。
    Turn { session: Session, turn: TurnHandle },
    /// 短编号对应的长 id（库里没有这个号是 None）。
    LongIds(Vec<(u32, Option<Id>)>),
    Ai(Arc<AiInfo>),
    /// 导入或导出的进度和结果（后台线程主动推来的，不是哪个界面请求的回复，没有票号）。
    Transfer(Kind, Phase),
    /// 状态条说一句话（备份、恢复的进展和失败原因；后台线程推来的）。
    Said(String),
    /// 成功写入的一组操作，可以从通知直接撤销。
    Undoable(String),
    /// 备份已恢复成这个新文件夹：外壳换过去（window.rs `reply`）。
    Restored(PathBuf),
    /// SetLook 写完重读的设置：外壳按它换主题层（window.rs），设置页、白板的笔按它显示。
    Look(Arc<Settings>),
    /// 搜索结果：查询和各条（节点 id、标题、摘要）。
    Found(String, Vec<crate::search::Hit>, Vec<crate::search::ChatHit>),
    /// 只读命令 Read 的回答：命令名、回答（失败是 Null）。
    Read(&'static str, Value, u64),
    /// 设置页统计：`note_stats`、`usage_days` 的原样回答（读不到是 Null），由 me_data.rs 读成摘要。
    Stats { notes: Value, usage: Value },
    /// 历史版本的白板（只含这一块）。
    Canvas { region: Id, rev: u64, snap: Snapshot },
    /// 历史版本的组件（那时还没有就是 None）。
    Component { id: Id, rev: u64, comp: Option<kb_domain::Component> },
    /// 全部地图的镜头与排序状态（`map_state` 表）。
    MapViews(Vec<kb_domain::MapView>),
    /// 请求没做成：一句话，外壳放进全局状态条（window.rs `reply`）。只替换本来回 Done 的请求。
    Failed(String),
    /// 点了「现在整理」但一条能用的连接都没有：外壳在状态条说选的那条缺了什么，带"去设置"（window.rs `reply`）。
    NoModel(String),
    /// 整理线程推来的进度和结果（后台推的，没有票号）：聊天栏状态行的整理钮显示。
    Organize(crate::organize_event::Event),
}

/// 界面发出的一个请求的票号（page.rs `Outbox::send` 按发出顺序编）：回复原样带回，界面凭它认出是自己哪一次发的。
pub type Ticket = u64;

/// 一个请求做完的回复。ticket：界面发的才有；命令线程自己、后台线程排回队列的（登录检查、整理、导入导出进度、推送）没有——
/// 是不是"界面的那一次"由来路定，不靠认回复的种类。rev：这个请求发布的快照版本，失败或什么也没改是 None。
pub struct Applied {
    pub ticket: Option<Ticket>,
    pub rev: Option<u64>,
    pub reply: Reply,
}

