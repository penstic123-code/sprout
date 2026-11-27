//! 截图往知识库里造素材的命令：以用户身份走命令层（和用户、AI 用的是同一条路）。只给 `--shots chat` 用；
//! 和 demo.rs 一样在界面线程之外（离屏、开窗口之前），所以 check-deps 规则七放行这个文件。

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use serde_json::{Value, json};

/// 以用户身份执行一条命令（截图里造"又改过一次"、"整理之后用户确认过"用）。
pub fn act(engine: &Engine, name: &str, args: Value) -> Value {
    engine.exec(name, args, &Ctx::new(Actor::User)).expect("截图里执行命令失败")
}

/// 往白板上放几张草稿。
pub fn drafts(engine: &Engine, titles: &[&str]) {
    for t in titles {
        engine
            .exec("batch", json!({ "commands": [{ "name": "create", "args": { "title": t } }, { "name": "place", "args": { "node": "$0", "region": "main", "pos": [0, 0] } }] }), &Ctx::new(Actor::User))
            .expect("截图里放草稿失败");
    }
}
