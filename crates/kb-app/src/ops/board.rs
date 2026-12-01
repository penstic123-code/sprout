//! 白板上写入的几步：新卡、丢掉空卡、排版、编辑页写回（正文、标题、高度）；一步一个命令，记进撤销栈。

use kb_domain::{Id, Import, Snapshot, media};
use serde_json::{json, Value};

use super::{Reply, Worker, history::creates};
use crate::{attach_files, board_steps as steps};

impl Worker {
    /// 新卡结束编辑时还是空的：删掉（命令 discard_empty 判断），并进建它的那组（`History::fold`）。"建它的那次"= 那条操作里这张笔记从无到有。
    pub(super) fn discard(&mut self, node: Id) {
        let Some(op) = self.run("discard_empty", json!({ "node": node })).and_then(|o| o["op"].as_str().map(String::from)) else { return };
        let store = self.engine.store();
        self.history.fold(op, |c| creates(store, c, node));
    }

    /// 建卡 + 放到白板是一次操作（命令 new_card，规则在命令层）。返回新实例。
    pub(super) fn create(&mut self, pos: [f64; 2], here: Option<Id>, into: Option<Id>, kind: Option<&str>, style: Option<String>) -> Option<Id> {
        let out = self.act("new_card", json!({ "pos": pos, "here": here, "into": into, "kind": kind, "style": style }))?;
        out["results"][1]["instance"].as_str()?.parse().ok()
    }

    /// 力导向排当前空间里的一块区域（命令 arrange）。
    pub(super) fn arrange(&mut self, space: Option<Id>, region: Id, pinned: &[Id], spacing: f64) {
        self.act("arrange", json!({ "space": space, "region": region, "pinned": pinned, "spacing": spacing }));
    }

    /// 自由文字保存的第二步：同步标题、按文字重算高度（move 到原位、带 size），合成一个 batch。
    /// 紧跟在正文写回（`Rewrite`）之后，并进它那一组：一次保存一次撤销，不留"只撤了高度"的半步。
    pub(super) fn patch(&mut self, snap: &Snapshot, node: Id, title: Option<String>, resize: Option<(Id, [f64; 2])>) {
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
    pub(super) fn rewrite(&mut self, snap: &Snapshot, node: Id, range: std::ops::Range<usize>, old: &str, new: &str, join: bool) -> bool {
        let Some(body) = snap.nodes.get(&node).map(|n| &n.body) else {
            eprintln!("写不回：笔记 {node:?} 不在了");
            return false;
        };
        let next = kb_domain::rewrite::splice(body, range, old, new);
        self.typed("patch", json!({ "node": node, "body": next }), join)
    }

    /// 编辑页打字的一次写入（正文、标题）：记进撤销，join 时并进上一组（`History::typed`）。返回写进去没有。
    pub(super) fn typed(&mut self, name: &str, args: Value, join: bool) -> bool {
        let Some(op) = self.run(name, args).and_then(|o| o["op"].as_str().map(String::from)) else { return false };
        self.history.typed(op, join);
        true
    }


    /// 文件放上白板（`Request::Attach`）：规划交给 attach_files，落点一次写入。
    pub(super) fn attach(&mut self, snap: &Snapshot, files: Vec<std::path::PathBuf>, spot: attach_files::Spot, theme: &kb_theme::Theme) -> Reply {
        let plan = attach_files::plan(&*self.engine.shared_store(), snap, &self.engine.settings().space, files, &spot, theme);
        if let Some(args) = plan.place {
            self.act("place_items", args);
        }
        Reply::Dropped { found: plan.found, unread: plan.unread }
    }

    /// 浮条改样式（`Request::Restyle`）。
    pub(super) fn restyle(&mut self, snap: &Snapshot, ids: &std::collections::HashSet<Id>, edit: &kb_theme::PatchEdit) -> Reply {
        let (list, skipped) = steps::restyle_steps(snap, ids, edit);
        self.batch(list);
        Reply::Restyled { skipped }
    }

    /// 换封面图（`Request::SetCover`）：传送门走 update_portal，别的卡走样式覆盖。
    pub(super) fn set_cover(&mut self, snap: &Snapshot, ids: &std::collections::HashSet<Id>, file: &std::path::Path) -> Reply {
        match self.engine.store().import_file(Import::Path(file)) {
            Ok(imported) => {
                let src = format!("{}/{imported}", media::FILES_DIR);
                let portal_ids: Vec<Id> = ids.iter().copied().filter(|id| snap.components.get(id).is_some_and(|c| c.kind == kb_domain::portal::KIND)).collect();
                if !portal_ids.is_empty() {
                    let list: Vec<Value> = portal_ids.into_iter().map(|id| json!({ "name": "update_portal", "args": { "component": id, "cover": src } })).collect();
                    self.batch(list);
                } else {
                    let (list, skipped) = steps::restyle_steps(snap, ids, &kb_theme::PatchEdit::Cover(Some(src)));
                    self.batch(list);
                    return Reply::Restyled { skipped };
                }
            }
            Err(e) => self.fail(format!("导入白板封面图片失败：{e}")),
        }
        Reply::Done
    }

    /// 换卡包封面图（`Request::SetDeckCover`）。
    pub(super) fn set_deck_cover(&mut self, deck: Id, file: &std::path::Path) {
        match self.engine.store().import_file(Import::Path(file)) {
            Ok(imported) => {
                let src = format!("{}/{imported}", media::FILES_DIR);
                self.act("set_property", json!({ "node": deck, "key": "cover", "value": src }));
            }
            Err(e) => self.fail(format!("导入卡包封面图片失败：{e}")),
        }
    }
}
