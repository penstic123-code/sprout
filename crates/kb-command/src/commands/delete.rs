//! delete：删白板上的卡或区域、自建页面（浮条"⋯"、右键菜单、页面的关闭钮）。一次操作，撤销一下全回来。
//! 删的是那张卡本身（笔记、它的全部实例）和连着它的线：别的笔记里指向它的关系一并拿掉。也可以直接给笔记 id（`nodes`：不在白板上的草稿）。
//! 删区域只删区域这一张枢纽卡：里面的卡留在原处，由 `nest::follow`（第 4 条，父实例被删）挂到上一层并换算位置。

use std::collections::BTreeSet;

use kb_domain::{Change, Id};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::remove};

pub struct Delete;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    instances: Vec<Id>,
    #[serde(default)]
    nodes: Vec<Id>,
    #[serde(default)]
    pages: Vec<Id>,
}

impl Command for Delete {
    fn name(&self) -> &'static str {
        "delete"
    }

    /// 聊天 AI 也能删（主人 2026-11-27，design/ai-demo.md「AI 权限」）：一轮一撤销、板上「AI 改了 N 张」能整轮撤回，删掉的也回来。
    /// 没人看着的调用方不删，由各自的禁用名单挡：每日整理（`[organize] tools_exclude`）、MCP（kb-bridge `MCP_DENY`）。
    fn traits(&self) -> Traits {
        Traits::default()
    }

    fn schema(&self) -> Value {
        obj("删掉白板上的几张卡或区域（连同连着它们的线），或几张自建页面（连同上面的块和笔迹）。删区域不删里面的卡。", &[("instances", ids("要删的实例 id")), ("nodes", ids("要删的卡片 id（连同它的全部实例）")), ("pages", ids("要删的页面（区域 id）"))], &[])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let nodes: BTreeSet<Id> = a.instances.iter().filter_map(|&i| cx.snap.instance(i)).map(|i| i.node).chain(a.nodes.iter().copied().filter(|n| cx.snap.nodes.contains_key(n))).collect();
        let comps: Vec<_> = a.instances.iter().filter_map(|&i| cx.snap.components.get(&i).cloned()).collect();
        let pages: Vec<_> = a.pages.iter().map(|p| cx.snap.regions.get(p).filter(|r| r.page.is_some()).ok_or_else(|| format!("没有这张页面：{p}"))).collect::<Result<_, _>>()?;
        if nodes.is_empty() && comps.is_empty() && pages.is_empty() {
            return Err("没有要删的".into());
        }
        let mut changes = remove(cx.snap, &nodes);
        for c in comps {
            changes.push(Change::Component { before: Some(c), after: None });
        }
        for r in pages {
            // 删页面：上面的组件、笔迹一起删，一次撤销全回来。
            changes.extend(cx.snap.components.values().filter(|c| c.region == r.id).map(|c| Change::Component { before: Some(c.clone()), after: None }));
            changes.extend(cx.snap.strokes.values().filter(|s| s.region == r.id).map(|s| Change::Stroke { before: Some(s.clone()), after: None }));
            changes.push(Change::Region { before: Some(r.clone()), after: None });
        }
        Ok(Plan::write(changes, json!({ "deleted": nodes, "pages": a.pages })))
    }
}
