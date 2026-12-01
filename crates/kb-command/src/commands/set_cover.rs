//! 命令 set_cover：给一批选中的对象换封面图（库内 `files/<名>`）。选中里有传送门就只改传送门的封面（update_portal）；
//! 否则给每个实例的样式覆盖写 `cover` 键，覆盖里别的键原样留下（合并是 `kb_settings::set_key`，和浮条同一处）。
//! 覆盖是手写的、解析不了的实例不动，数进输出的 `skipped`。一次操作。

use kb_domain::{portal, Id};
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct SetCover;

#[derive(Deserialize)]
struct Args {
    targets: Vec<Id>,
    cover: String,
}

impl Command for SetCover {
    fn name(&self) -> &'static str {
        "set_cover"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "给一批实例或传送门组件换封面图。",
            &[("targets", ids("实例 id 或传送门组件 id")), ("cover", string("封面图（库内 files/<名>）"))],
            &["targets", "cover"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let portals: Vec<Id> = a.targets.iter().copied().filter(|id| cx.snap.components.get(id).is_some_and(|c| c.kind == portal::KIND)).collect();
        let mut skipped = 0;
        let steps = if portals.is_empty() {
            cx.snap
                .instances
                .iter()
                .filter(|i| a.targets.contains(&i.id))
                .filter_map(|i| match kb_settings::set_key(i.style.as_deref(), "cover", Some(&a.cover)) {
                    Ok(style) => (style != i.style).then(|| step("style", json!({ "target": i.id, "style": style, "pad": i.pad }))),
                    Err(e) => {
                        eprintln!("实例 {:?} 的样式覆盖解析不了，没有换封面：{e}", i.id);
                        skipped += 1;
                        None
                    }
                })
                .collect()
        } else {
            portals.into_iter().map(|id| step("update_portal", json!({ "component": id, "cover": a.cover }))).collect()
        };
        let mut plan = run_steps(cx, steps)?;
        plan.output["skipped"] = json!(skipped);
        Ok(plan)
    }
}
