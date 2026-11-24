//! 命令的形状（plan.md 4.1、6）：意图进，一组 Change 出，不写入。

use kb_domain::{Change, Snapshot, Store};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use crate::schema::{array, integer, number, obj, one_of, pair, string};

/// plan 能看到的世界：最新快照，和（撤销要查操作日志用的）存储接口。
pub struct Cx<'a> {
    pub snap: &'a Snapshot,
    pub store: &'a dyn Store,
    /// 历史回放的缓存（read_canvas 用）。
    pub replay: &'a crate::replay_cache::Replay,
    pub settings: &'a crate::Settings,
    /// 谁在做（提议关系时记进来源）。
    pub ctx: &'a crate::Ctx,
}

pub struct Plan {
    pub changes: Vec<Change>,
    /// 给调用方看的结果：新建的 id、读到的内容……
    pub output: Value,
    /// 这是对哪个操作的撤销。
    pub undoes: Option<String>,
}

impl Plan {
    pub fn write(changes: Vec<Change>, output: Value) -> Plan {
        Plan { changes, output, undoes: None }
    }

    pub fn read(output: Value) -> Plan {
        Plan::write(Vec::new(), output)
    }
}

pub trait Command: Sync {
    fn name(&self) -> &'static str;
    /// 参数的 JSON Schema（type 为 object，顶层 description 是命令用途）；CLI 帮助、AI 工具、MCP 工具、执行前校验都读这一份。
    fn schema(&self) -> Value;
    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String>;
}

pub fn parse_args<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("参数不对：{e}"))
}
