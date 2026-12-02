//! 存储接口（plan.md 2.2）：命令层只认这个 trait，由 kb-app / kb-cli 在启动时接上 kb-store。

use std::{collections::HashMap, fmt, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{recall::Review, Change, Excerpt, HiddenPair, HiddenQuery, Hit, Id, Key, MapView, Message, SearchMode, Session, Snapshot, Tokens, Usage, UsageDay};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    User,
    Ai,
    Cli,
    Mcp,
    /// 用户在别的编辑器里改了 notes/ 下的文件，由文件监听记下。
    External,
}

/// 一次写入（plan.md 4.2 第 1 步）。
#[derive(Clone, Debug)]
pub struct Operation {
    pub id: String,
    pub actor: Actor,
    pub session: Option<String>,
    /// 调用方看到的全局序号；和当前不一致就拒绝。
    pub expected_rev: Option<u64>,
    /// 这是对哪些操作的撤销（一组一起撤销是一个操作；空 = 不是撤销）。
    pub undoes: Vec<String>,
    pub changes: Vec<Change>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpStatus {
    Pending,
    Done,
    Undone,
    /// 第 4 步补不完的 pending（写文件一直失败）：隔离起来，记录和改动原样留在日志里，不再重做、不挡后面的写入和打开。
    Failed,
}

#[derive(Clone, Debug)]
pub struct OpRecord {
    pub rev: u64,
    pub op: Operation,
    pub status: OpStatus,
}

#[derive(Clone, PartialEq, Debug)]
pub enum StoreError {
    /// 版本过期；带当前版本，调用方重新读再改。
    Conflict { current: u64 },
    /// 知识库正被另一个进程打开（它拿着 `.kb/owner.lock`）：同一时刻只有一个进程拥有一个库，别的经它转发（kb-bridge）。
    Busy,
    Failed(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { current } => write!(f, "版本过期，当前版本 {current}"),
            Self::Busy => f.write_str("知识库正被另一个程序打开"),
            Self::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for StoreError {}

pub trait Store: Send + Sync {
    /// 最新快照；不读盘、不等锁。
    fn snapshot(&self) -> Arc<Snapshot>;
    /// 写入一次操作，返回它的版本号。重复的 operation id 直接返回上次的版本号。
    fn apply(&self, op: Operation) -> Result<u64, StoreError>;
    /// 全文搜索，按相关度排序。
    fn search(&self, query: &str, limit: usize) -> Result<Vec<Id>, StoreError>;
    /// 检索（命令层 `search` 的入口）：装了向量检索就混合，否则只用全文。
    fn retrieve(&self, query: &str, limit: usize, mode: SearchMode) -> Result<Vec<Hit>, StoreError>;
    /// 向量近邻（见 `Retriever::similar`）；没装向量检索就是空的。
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError>;
    /// 给表里还没有向量的概念算向量（`Retriever::embed_concepts`）；没装向量检索就什么也不做。
    fn embed_concepts(&self) -> Result<(), StoreError>;
    /// 隐藏联系的候选卡对（`Retriever::hidden_pairs`）；没装向量检索就是空的。
    fn hidden_pairs(&self, sources: &[Id], q: &HiddenQuery) -> Result<Vec<HiddenPair>, StoreError>;
    /// 每张写过概念的卡当时的"标题 + 正文"哈希（`fnv64`）；整理拿它找出新卡和改过的卡。
    fn concept_hashes(&self) -> Result<HashMap<Id, u64>, StoreError>;
    /// 概念一次写入：`put` 里每张卡的旧概念整批换成新的（卡 id、哈希、模型名、概念文字，向量待算），再删 `remove` 的全部概念。
    /// 由写入线程落盘，不进操作日志、不可撤销。
    fn put_concepts(&self, put: Vec<(Id, u64, String, Vec<String>)>, remove: Vec<Id>) -> Result<(), StoreError>;
    /// 卡的要点（只给 AI 看，design/tokens.md 第 6 节）：表里的哈希和 `hash`（`Node::text_hash`）不同就是 None，过期要点拿不出来。
    fn gist(&self, id: Id, hash: u64) -> Result<Option<String>, StoreError>;
    /// 要点一次写入：`put` 是（卡 id、哈希、模型名、要点），同 id 的旧行换掉；再删 `remove` 的行。写入线程落盘，不进操作日志、不可撤销。
    fn put_gists(&self, put: Vec<(Id, u64, String, String)>, remove: Vec<Id>) -> Result<(), StoreError>;
    fn op(&self, id: &str) -> Result<Option<OpRecord>, StoreError>;
    /// 版本号大于 `rev` 的操作，从旧到新；有一条读不懂就报错（撤销、回放要完整的记录）。
    fn ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError>;
    /// 同上，读不懂的跳过：只用来列出做过什么。
    fn readable_ops_after(&self, rev: u64) -> Result<Vec<OpRecord>, StoreError>;
    /// 撤销、重做的冲突检查：版本号大于 `rev`、仍然算数（没撤销、不是撤销本身）、碰了 `keys` 里任一对象的操作 id，从旧到新。
    /// 读不懂的行只要看得出改了哪些对象就不挡；连这个都看不出时报错（安全优先，宁可不撤）。
    fn conflicts_after(&self, rev: u64, keys: &[Key]) -> Result<Vec<String>, StoreError>;
    /// 全部会话，从旧到新。会话和消息不进快照（量大、画面不用），按需从库里读。
    fn sessions(&self) -> Result<Vec<Session>, StoreError>;
    /// 一个会话的全部消息，按 seq 从小到大。
    fn messages(&self, session: Id) -> Result<Vec<Message>, StoreError>;
    /// 每张复习过的卡最新的一次复习（= 它现在的记忆状态，recall.rs）。和会话一样不进快照，按需读。
    fn last_reviews(&self) -> Result<Vec<Review>, StoreError>;
    /// 记一次模型请求的用量（design/tokens.md 第 7 节）：由写入线程落盘，不进操作日志。
    fn add_usage(&self, usage: Usage) -> Result<(), StoreError>;
    /// 把 SQLite 库一致地复制到 `dest`（备份用，`dest` 必须还不存在），紧接着在写入线程上跑 `then`（备份拿它去打包库文件夹）：
    /// 副本和 `then` 之间写入线程不处理别的写入，所以数据库和文件是同一个时间点；写入排队等着，读不受影响。不是复制活着的 WAL 库文件。
    fn backup_db(&self, dest: &std::path::Path, then: Box<dyn FnOnce() -> Result<(), String> + Send>) -> Result<(), StoreError>;
    /// 这个会话里这种活最近一次请求的用量；没有就是 None。长对话压缩按它判断要不要压（design/tokens.md 第 2 节）。
    fn last_usage(&self, session: Id, task: &str) -> Result<Option<Tokens>, StoreError>;
    /// 最近 `days` 天（含今天，按本机日期）的用量，按天、活、模型合计，天从旧到新。
    fn usage_days(&self, days: u32) -> Result<Vec<UsageDay>, StoreError>;
    /// 往 `files/` 放一个文件（design/canvas-objects.md「交互」）：全程序唯一的入口，`attach`、导入、摘录截图都调它。
    /// 一律复制、不动原文件；保留原名，重名且内容不同加后缀，内容相同复用已有那份。返回 files/ 里的文件名。
    /// 不是 `Change`、不进操作日志：先复制再提交改动，崩溃在中间只多一个没人引用的文件，重复做无害。
    fn import_file(&self, file: Import) -> Result<String, StoreError>;
    /// 每篇笔记现在真实的文件名（不带 `.md`；重名按谁先写下分到 `名 2`……）。导出按它命名、改写双链，不自己再算一遍。
    fn file_stems(&self) -> Result<std::collections::HashMap<Id, String>, StoreError>;
    /// 给一张新卡预定它的文件名（不带 `.md`）：第一个磁盘上没有、也没被别人预定的 `标题`、`标题 2`……；这张卡落盘时一定落在这个名字上，
    /// 别的卡（同时新建的同标题卡）绕开它。导入靠它在建卡前就把双链写成最终的 `[[名 2]]`。
    fn claim_stem(&self, id: Id, title: &str) -> Result<String, StoreError>;
    /// 给模型看的短编号（design/tokens.md 第 4 节）：没有号的 id 由写入线程分配，号码全库唯一、永不变、不复用。按入参顺序返回。
    fn short_ids(&self, ids: &[Id]) -> Result<Vec<u32>, StoreError>;
    /// 短编号换回 id；没分配过的号是 None。
    fn long_id(&self, n: u32) -> Result<Option<Id>, StoreError>;
    /// 一本书上全部摘录的位置（`excerpt_index`，只有位置，没有 quote 和日期）；书上画标记时查它。
    fn excerpts(&self, book: Id) -> Result<Vec<(Id, Excerpt)>, StoreError>;
    /// 读到哪：读过的书和各自的页码或 CFI 文本，最近记的在前。
    fn readings(&self) -> Result<Vec<(Id, String)>, StoreError>;
    /// 记读到哪：由写入线程落盘，不进操作日志、不可撤销。
    fn set_reading(&self, book: Id, position: &str) -> Result<(), StoreError>;
    /// 全部地图的镜头与排序状态（`map_state` 表，按 `ord` 升序）。
    fn map_views(&self) -> Result<Vec<MapView>, StoreError>;
    /// 单张地图的镜头状态（`map` 为 `"main"` 或独立地图框实例 id）。
    fn map_view(&self, map: &str) -> Result<Option<MapView>, StoreError>;
    /// 写入一张地图的镜头状态：由写入线程落盘，不进操作日志、不可撤销。
    fn set_map_view(&self, view: &MapView) -> Result<(), StoreError>;
    /// 这份文件（内容哈希 `fnv64_bytes`）取过文字没有。
    fn has_extract(&self, hash: u64) -> Result<bool, StoreError>;
    /// 这份文件取出的全部页，按页序；没取过是空的。
    fn extract(&self, hash: u64) -> Result<Vec<crate::extract::Page>, StoreError>;
    /// 已取过字的 files/ 文件：名字（如 `files/书.pdf`）→ 取字时的大小和修改时间。打开时只补取不在这里、或戳变了的文件。
    fn extract_stamps(&self) -> Result<HashMap<String, crate::extract::FileStamp>, StoreError>;
    /// 卡引用的附件和它们取出的文字（design/inbox.md 5.6）；`None` = 全库。只含已取过字的文件。
    fn attachments(&self, node: Option<Id>) -> Result<Vec<crate::extract::Attachment>, StoreError>;
    /// 附件文字有变（取完字、卡改了引用）的卡，取走并清空。只有一个消费者：向量检索的后台线程。
    fn take_attachment_dirty(&self) -> Vec<Id>;
    /// 这张卡的附件文字里命中问句的那一页：(文件和页, 这页里命中的行；没有就是页首)。没命中是 None。
    fn attachment_hit(&self, node: Id, query: &str) -> Result<Option<(crate::extract::FilePage, String)>, StoreError>;
    /// 一个 files/ 文件取完字：`name` 现在是内容 `hash`（取字时的戳 `stamp`），`pages` 是取出的全部页；
    /// 这份内容早就取过（别的名字、库重建后补登记）时 `pages` 是 None，只记名字。引用这个名字的卡随之可检索。
    /// 交给写入线程就返回、不等落盘：调用方是 kb-reader 的文档线程，不能为了等一次写入挡住看得见的页。
    /// 不进操作日志、不可撤销；没写成（崩溃、出错）下次打开时补取（kb-reader extract）。
    fn put_extract(&self, name: &str, stamp: crate::extract::FileStamp, hash: u64, pages: Option<Vec<crate::extract::Page>>) -> Result<(), StoreError>;
}

/// `import_file` 收的东西：库外的文件，或内存里的字节（粘贴来的截图）连同它该叫的名字。
pub enum Import<'a> {
    Path(&'a std::path::Path),
    Bytes { name: &'a str, data: &'a [u8] },
}
