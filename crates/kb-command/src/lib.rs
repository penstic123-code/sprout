//! 命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。

pub mod clock;
mod board_tint;
mod command;
mod commands;
mod flashcards;
mod goals;
mod grant;
mod grow;
mod ids;
mod measure;
mod model_text;
mod nest;
mod notes;
mod page_sync;
pub mod page_template;
mod props;
mod query;
mod replay_cache;
mod schema;
mod settings;
mod spot;
mod summary;
mod target;
mod tool_schema;
mod view_rows;
mod view_window;

use std::sync::Arc;

use kb_domain::{Actor, Operation, Store, StoreError};
use serde_json::{json, Value};

pub use command::{Centre, Command, Cx, Plan, Traits};
pub use commands::{card_face, TOPIC_KIND};
pub use grant::{new_token, Done, TurnGrant, ENV_TURN, ENV_TURN_DENY, OVER_LIMIT};
pub use ids::fix_for_shots;
pub use measure::{Card, Geo, Measure};
pub use schema::id as id_param;
pub use settings::{PageSettings, Settings, SpaceSettings, UsageSettings};
pub use spot::{at_args, crowded, room_in};
pub use model_text::{clip, compact, decode, render, shorten, shorten_lines, tool_call, OutputSettings, ShortIds, ToolOut};
pub use target::main as main_board;
pub use summary::{board_summary, canvas_summary, selected_lines, summary_delta};
pub use tool_schema::{describe, slim, tool_specs, ToolSpec};
pub use view_rows::{calendar_of, feed as view_feed, rows as view_rows};

#[derive(Debug)]
pub enum Error {
    Unknown(String),
    /// 参数不对，或者按当前状态做不了（找不到节点、会成环、撤销有冲突……）。
    Plan(String),
    /// 版本过期等；`Conflict` 时调用方重新读再改（没钉 rev 的 `exec` 自己会重新规划，见 exec）。
    Store(StoreError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(n) => write!(f, "没有这个命令：{n}"),
            Self::Plan(m) => f.write_str(m),
            Self::Store(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// 一次调用的身份信息（plan.md 4.2 第 1 步）。
pub struct Ctx {
    pub actor: Actor,
    pub session: Option<String>,
    /// 不填就用 plan 时看到的版本：期间有别人写入就算冲突。
    pub expected_rev: Option<u64>,
    /// 是 AI 在做时，用的哪个模型（提议关系时记进来源）。
    pub model: Option<String>,
    /// 这个调用方禁用的命令（kb-ai 的 tools_exclude、kb-mcp 的名单）。顶层和 batch 每一步都查，夹在 batch 里也绕不过。
    /// "只归用户"不写在这里，读命令自己的标记（`Traits::user_only`）。
    pub deny: Vec<String>,
    /// 指定这次写入的操作 id：同一个 id 再交一次，存储直接认作做过（投递口按文件名和内容哈希算，崩溃后重收、两台电脑同收都只进一次）。
    /// 不写就新生成。
    pub op: Option<String>,
}

impl Ctx {
    pub fn new(actor: Actor) -> Ctx {
        Ctx { actor, session: None, expected_rev: None, model: None, deny: Vec::new(), op: None }
    }
}

/// 这个调用方能不能用这个命令：只归用户的拒绝 AI / MCP，调用方禁用的（`Ctx::deny`）也拒绝。
/// 顶层（`Engine::plan`）和 batch 每一步都只过这一道，权限只有这一个入口。
pub(crate) fn admit(cmd: &dyn Command, ctx: &Ctx) -> Result<(), String> {
    if cmd.traits().user_only && !matches!(ctx.actor, Actor::User | Actor::Cli) {
        return Err(format!("{} 只能由用户本人用", cmd.name()));
    }
    if ctx.deny.iter().any(|d| d == cmd.name()) {
        return Err(format!("这里不能用命令：{}", cmd.name()));
    }
    Ok(())
}

pub struct Engine {
    store: Arc<dyn Store>,
    replay: replay_cache::Replay,
    settings: Settings,
    grants: grant::Grants,
    /// 界面此刻正拖着、正编辑的实例：`room` 不挪它们（界面经 `set_busy` 写，规划时读一次）。
    busy: std::sync::Mutex<std::collections::HashSet<kb_domain::Id>>,
    /// 用户眼前这块白板的地址（界面经 `set_here` 写）：写板的命令没给白板时落在这里（target.rs）。没开软件是 None，落主地图。
    here: std::sync::Mutex<Option<kb_domain::Id>>,
    /// 用户正看着的那张地图和视野中心（界面经 `set_here` 写）：没给坐标的卡放在这附近（target.rs `near`）。
    centre: std::sync::Mutex<Option<Centre>>,
    /// 软件起的"现在整理"入口（`set_organizer`）：返回给模型的一句话（started / already running）或选的连接的问题。
    organizer: std::sync::OnceLock<Organizer>,
    /// 软件装的量卡法（`set_measure`，measure.rs）：放卡、让位、长高顶边不动都按量好的尺寸；没装按槽估。
    measure: std::sync::OnceLock<Measure>,
}

/// 起一轮后台整理；立刻返回，不等整理跑完。
pub type Organizer = Arc<dyn Fn() -> Result<String, String> + Send + Sync>;

impl Engine {
    /// settings：`Settings::load(Some(知识库文件夹))`；测试用 `Settings::load(None)`。
    pub fn new(store: Arc<dyn Store>, settings: Settings) -> Engine {
        Engine { store, replay: replay_cache::Replay::new(settings.replay.cache_size), settings, grants: Default::default(), busy: Default::default(), here: Default::default(), centre: Default::default(), organizer: Default::default(), measure: Default::default() }
    }

    /// 命令层设置（打开知识库时读的那一份；白板的 `[space]` 也从这里取，不另读文件）。
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// 软件启动时挂上"现在整理"入口，聊天 AI 的 `organize` 才起得了整理；只能挂一次。
    pub fn set_organizer(&self, organizer: Organizer) {
        let _ = self.organizer.set(organizer);
    }

    /// 软件打开知识库时装上量卡法（kb-scene ruler.rs 包一层）；只能装一次。
    pub fn set_measure(&self, measure: Measure) {
        let _ = self.measure.set(measure);
    }

    /// 设置里的 `[space]` 加量卡法：命令层以外要"东西多大"（AI 演示找落点、界面问挤不挤）也经它。
    pub fn geo(&self) -> Geo<'_> {
        Geo { cfg: &self.settings.space, measure: self.measure.get() }
    }

    /// 界面报来的"正在动"的实例（拖开始写、松手清）；会话线程上的 AI 放东西时 `room` 绕开它们。
    pub fn set_busy(&self, ids: std::collections::HashSet<kb_domain::Id>) {
        *self.busy.lock().expect("busy 锁坏了") = ids;
    }

    /// 界面报来的"用户眼前这块白板"（kb-app nav.rs `board_here` 的结果，经命令线程转来）和正看着的地图、视野中心。
    pub fn set_here(&self, here: Option<kb_domain::Id>, centre: Option<Centre>) {
        *self.here.lock().expect("here 锁坏了") = here;
        *self.centre.lock().expect("centre 锁坏了") = centre;
    }

    pub fn store(&self) -> &dyn Store {
        &*self.store
    }

    /// 同一个存储的共享句柄：导入、导出线程（kb-import）要自己拿一份。
    pub fn shared_store(&self) -> Arc<dyn Store> {
        self.store.clone()
    }

    /// 一个命令的参数格式（decode 按它把 `#n` 换回长 id）。
    pub fn schema(&self, name: &str) -> Result<Value, Error> {
        Ok(commands::find(name).ok_or_else(|| Error::Unknown(name.into()))?.schema())
    }

    /// 所有命令的名字和参数格式。
    pub fn commands(&self) -> Vec<(&'static str, Value)> {
        self::commands()
    }

    /// 执行一个命令。写入类的结果里带 `op`（操作 id，撤销用）和 `rev`。
    /// 调用方没钉 rev 时，规划到写入之间别人先写了（Conflict）就按新快照重新规划：plan 是快照的纯函数，重来最多 3 次；钉了 rev 的调用方要自己看到冲突。
    pub fn exec(&self, name: &str, args: Value, ctx: &Ctx) -> Result<Value, Error> {
        let mut tries = 0;
        loop {
            match self.exec_once(name, args.clone(), ctx) {
                Err(Error::Store(StoreError::Conflict { .. })) if ctx.expected_rev.is_none() && tries < 3 => tries += 1,
                done => return done,
            }
        }
    }

    fn exec_once(&self, name: &str, args: Value, ctx: &Ctx) -> Result<Value, Error> {
        let snap = self.store.snapshot();
        let plan = self.plan(&snap, name, args, ctx)?;
        let mut out = plan.output;
        let (op, rev) = if plan.changes.is_empty() && plan.undoes.is_empty() {
            (None, snap.rev)
        } else {
            let id = ctx.op.clone().unwrap_or_else(ids::new_op_id);
            let op = Operation {
                id: id.clone(),
                actor: ctx.actor,
                session: ctx.session.clone(),
                expected_rev: ctx.expected_rev.or(Some(snap.rev)),
                undoes: plan.undoes,
                changes: plan.changes,
            };
            (Some(id), self.store.apply(op).map_err(Error::Store)?)
        };
        if let Value::Object(m) = &mut out {
            m.insert("rev".into(), json!(rev));
            if let Some(op) = op {
                m.insert("op".into(), json!(op));
            }
        }
        Ok(out)
    }

    /// 只算 plan、不写入（commands.md 4.1 `preview`）：整理把大改动记成"待确认"之前用它校验参数和当前状态。
    pub fn preview(&self, name: &str, args: Value, ctx: &Ctx) -> Result<Value, Error> {
        Ok(self.plan(&self.store.snapshot(), name, args, ctx)?.output)
    }

    /// 只算出改动、不写入：离屏截图把它盖在内存里的快照上看效果。
    pub fn preview_changes(&self, name: &str, args: Value, ctx: &Ctx) -> Result<Vec<kb_domain::Change>, Error> {
        Ok(self.plan(&self.store.snapshot(), name, args, ctx)?.changes)
    }

    fn plan(&self, snap: &kb_domain::Snapshot, name: &str, args: Value, ctx: &Ctx) -> Result<Plan, Error> {
        let cmd = commands::find(name).ok_or_else(|| Error::Unknown(name.into()))?;
        admit(cmd, ctx).map_err(Error::Plan)?;
        crate::schema::validate(&cmd.schema(), &args).map_err(Error::Plan)?;
        let mut plan = cmd.plan(&Cx { snap, store: &*self.store, replay: &self.replay, settings: &self.settings, ctx, busy: &self.busy, here: *self.here.lock().expect("here 锁坏了"), centre: *self.centre.lock().expect("centre 锁坏了"), organizer: &self.organizer, measure: &self.measure }, args).map_err(Error::Plan)?;
        // raw 的命令（撤销 / 重做原样倒回别的操作，settle 本身就是收拾的结果）不再按规则修；其余每次规划完保持空间父级和包含关系一致。
        if !cmd.traits().raw && !plan.changes.is_empty() {
            let geo = self.geo();
            // 先定卡长高后的位置（顶边不动），再按新尺寸收拾框（nest 里框长大、让位都要量好的尺寸）。
            let sizes = geo.sizes(snap, &plan.changes);
            grow::follow(snap, &mut plan.changes, &sizes);
            nest::follow(snap, &mut plan.changes, geo, &sizes).map_err(Error::Plan)?;
            // 新嵌进框里的框没有自己的色就取一个，不和外面、兄弟撞（board_tint.rs）。
            board_tint::follow(snap, &mut plan.changes, &self.settings.space);
        }
        Ok(plan)
    }
}

/// 全部命令和参数格式（`kb <库>` 不写命令时列出来）：注册表是静态的，不用先打开知识库。
pub fn commands() -> Vec<(&'static str, Value)> {
    commands::ALL.iter().map(|c| (c.name(), c.schema())).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// 每个命令的 schema 都是合法的 object schema：有说明、required 都在 properties 里、每个字段有 type 和说明。
    #[test]
    fn every_schema_is_wellformed() {
        for c in commands::ALL {
            let (name, s) = (c.name(), c.schema());
            assert_eq!(s["type"], "object", "{name}");
            assert!(s["description"].as_str().is_some_and(|d| !d.is_empty()), "{name} 缺 description");
            let props = s["properties"].as_object().unwrap_or_else(|| panic!("{name} 缺 properties"));
            for r in s["required"].as_array().unwrap_or_else(|| panic!("{name} 缺 required")) {
                assert!(props.contains_key(r.as_str().unwrap()), "{name} 的 required {r} 不在 properties 里");
            }
            for (k, p) in props {
                assert!(p["type"].is_string() && p["description"].is_string(), "{name}.{k} 缺 type 或 description");
            }
        }
    }

    #[test]
    fn validate_reports_missing_and_wrong_type() {
        let s = commands::find("search").unwrap().schema();
        assert!(schema::validate(&s, &json!({ "query": "x", "limit": 3, "mode": "text" })).is_ok());
        assert!(schema::validate(&s, &json!({})).unwrap_err().contains("query"));
        assert!(schema::validate(&s, &json!({ "query": "x", "limit": "3" })).unwrap_err().contains("limit"));
        assert!(schema::validate(&s, &json!({ "query": "x", "mode": "fuzzy" })).unwrap_err().contains("mode"));
    }
}
