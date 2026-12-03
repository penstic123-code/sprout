//! 命令 organize：聊天 AI 让软件现在开一轮每日整理（和聊天栏的「现在整理」钮同一条路，design/organize.md）。
//! 整理在后台跑，这里只把请求交给软件挂在 `Engine` 上的入口就返回："started" / "already running"，选的连接用不了时是它的问题。
//! 没有软件在跑（kb-cli、--fake、测试）就是没有入口，说用不了。整理自己的会话不能再触发整理：`[organize] tools_exclude` 里有它；MCP 同样不给（`MCP_DENY`）。

use serde_json::{json, Value};

use crate::command::*;

pub struct Organize;

impl Command for Organize {
    fn name(&self) -> &'static str {
        "organize"
    }

    /// 触发库外的后台活：规划里就会起整理，所以不能放进 batch、也不能被 accept 重做。
    fn traits(&self) -> Traits {
        Traits { outside: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("现在开一轮每日整理（后台跑，立刻返回 started；已经在整理返回 already running）。只在用户要求整理时用。", &[], &[])
    }

    fn plan(&self, cx: &Cx, _args: Value) -> Result<Plan, String> {
        let organizer = cx.organizer.get().ok_or("这里没有软件在运行，不能整理")?;
        Ok(Plan::read(json!({ "organize": organizer()? })))
    }
}
