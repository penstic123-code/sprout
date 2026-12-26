//! 命令的形状（plan.md 4.1、6）：意图进，一组 Change 出，不写入。

use kb_domain::{Change, Id, Snapshot, Store};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use crate::schema::{array, boolean, id, ids, integer, number, obj, obj_placed, one_of, pair, string};

/// plan 能看到的世界：最新快照，和（撤销要查操作日志用的）存储接口。
pub struct Cx<'a> {
    pub snap: &'a Snapshot,
    pub store: &'a dyn Store,
    /// 历史回放的缓存（read_canvas 用）。
    pub replay: &'a crate::replay_cache::Replay,
    pub settings: &'a crate::Settings,
    /// 谁在做（提议关系时记进来源）。
    pub ctx: &'a crate::Ctx,
    /// 界面正拖着、正编辑的实例（`Engine::set_busy`）：`room` 不挪它们。
    pub busy: &'a std::sync::Mutex<std::collections::HashSet<Id>>,
    /// 用户眼前这块白板的地址（`Engine::set_here`，规划时读一次）：写板的命令没给白板时的落点（target.rs）。
    pub here: Option<Id>,
    /// 用户正看着的地图和视野中心（`Engine::set_here`）：没给坐标的卡放这附近（target.rs `near`）。
    pub centre: Option<Centre>,
    /// 软件挂在 Engine 上的"现在整理"入口（`organize` 命令用）；没有软件在跑就是空的。
    pub organizer: &'a std::sync::OnceLock<crate::Organizer>,
    /// 软件装的量卡法（`Engine::set_measure`）；命令要东西多大经 `geo()` 拿，不直接读设置。
    pub measure: &'a std::sync::OnceLock<crate::Measure>,
}

/// 用户正看着的地图（单独打开的那张地图的框实例，None = 主地图根空间）和视野中心（那张地图自己的坐标，同 `map_state`）。
pub type Centre = (Option<Id>, [f64; 2]);

impl Cx<'_> {
    /// 设置里的 `[space]` 加量卡法（measure.rs）。
    pub fn geo(&self) -> crate::Geo<'_> {
        crate::Geo { cfg: &self.settings.space, measure: self.measure.get() }
    }

    /// 此刻的"正在动"的集合（规划时读一次）。
    pub fn busy(&self) -> std::collections::HashSet<Id> {
        self.busy.lock().expect("busy 锁坏了").clone()
    }
}

pub struct Plan {
    pub changes: Vec<Change>,
    /// 给调用方看的结果：新建的 id、读到的内容……
    pub output: Value,
    /// 这是对哪些操作的撤销（空 = 不是撤销）。
    pub undoes: Vec<String>,
}

impl Plan {
    pub fn write(changes: Vec<Change>, output: Value) -> Plan {
        Plan { changes, output, undoes: Vec::new() }
    }

    pub fn read(output: Value) -> Plan {
        Plan::write(Vec::new(), output)
    }
}

/// 命令的能力标记：能不能进 batch / accept、跳不跳 follow、只归用户，都只读这一份（design/commands.md 4.3）。
#[derive(Clone, Copy, Default)]
pub struct Traits {
    /// 原样倒回或本身就是收拾结果（undo、redo、settle）：规划完不再按规则修（follow），也不能和别的命令合成一次。
    pub raw: bool,
    /// 读的是存储而不是快照（消息、复习记录）：放进 batch 时看不到前面步骤的改动，所以不许组合。
    pub reads_store: bool,
    /// 本身就是几个命令的组合（batch）：不再套进另一个 batch，也不能被 accept 当成一条提议重做。
    pub compound: bool,
    /// 只有用户本人（`Actor::User`、`Actor::Cli`）能用；AI、MCP 调用一律拒绝，夹在 batch 里也一样。
    pub user_only: bool,
    /// 规划时就触发库外的事（起后台整理）：不放进 batch，也不被 accept 重做。
    pub outside: bool,
}

impl Traits {
    /// 能不能作为一步放进 batch，或被 accept 照当前状态重做。
    pub fn composable(self) -> bool {
        !self.raw && !self.reads_store && !self.compound && !self.outside
    }
}

pub trait Command: Sync {
    fn name(&self) -> &'static str;
    /// 默认全 false：普通的读写命令。
    fn traits(&self) -> Traits {
        Traits::default()
    }
    /// 参数的 JSON Schema（type 为 object，顶层 description 是命令用途）；CLI 帮助、AI 工具、MCP 工具、执行前校验都读这一份。
    fn schema(&self) -> Value;
    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String>;
}

pub fn parse_args<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("参数不对：{e}"))
}
