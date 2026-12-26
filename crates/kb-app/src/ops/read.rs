//! 只读和转发：kb-bridge 转来的调用，历史版本的白板和组件（预览、截图用）。

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Import, Snapshot};
use serde_json::{json, Value};
use std::sync::mpsc;

use super::{Reply, Worker};

impl Worker {
    /// 转发来的调用：和直接开库时同一个 `kb_bridge::answer`，actor 照旧是 mcp / cli；写入记成一次动作（Ctrl+Z 撤得掉）。
    pub(super) fn remote(&mut self, call: &kb_bridge::Call, back: mpsc::Sender<Result<Value, String>>) {
        let answer = kb_bridge::answer(&self.engine, call, Some(&self.view));
        if let Some(op) = answer.op {
            self.record(vec![op]);
        }
        let _ = back.send(answer.reply);
    }

    /// 阅读页框选截图摘录（`Request::ExcerptImage`）：图存进库，再走 excerpt 命令。
    pub(super) fn excerpt_image(&mut self, name: &str, png: &[u8], mut args: Value, tag: u64) -> Reply {
        match self.engine.store().import_file(Import::Bytes { name, data: png }) {
            Ok(imported) => {
                if let Some(obj) = args.as_object_mut() {
                    obj.remove("text");
                    obj.insert("image".into(), json!(imported));
                }
                Reply::Read("excerpt", self.act("excerpt", args).unwrap_or_default(), tag)
            }
            Err(e) => {
                // 带回原标签，阅读页清理待打开、制卡状态并显示错误。
                let msg = format!("保存框选截图失败：{e}");
                eprintln!("{msg}");
                Reply::Read("excerpt", serde_json::json!({ "error": msg }), tag)
            }
        }
    }

    /// 读到哪一页（`Request::Reading`）：有新位置就先记，再回整张表。
    pub(super) fn reading(&mut self, mark: Option<(Id, u32)>) -> Reply {
        let store = self.engine.store();
        if let Some((book, page)) = mark
            && let Err(e) = store.set_reading(book, &page.to_string())
        {
            eprintln!("记不下读到哪：{e}");
        }
        let list = store.readings().inspect_err(|e| eprintln!("读不出读到哪：{e}")).unwrap_or_default();
        let list: Vec<Value> = list.into_iter().map(|(book, position)| json!({ "book": book, "position": position })).collect();
        Reply::Read("readings", Value::Array(list), 0)
    }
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
