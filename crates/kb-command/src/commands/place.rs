//! 命令 place：把一张卡放到白板某个区域的某个位置（区域不存在就新建），返回实例 id。
//! 结果里实例 id 也写在 `id` 下：batch 后面的步骤用 "$N" 引用它（例如建框再把卡挪进去，kb-app ops.rs `frame_steps`）。

use kb_domain::{Change, Id, Instance};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::node_id};

pub struct Place;

#[derive(Deserialize)]
struct Args {
    node: String,
    region: Option<String>,
    pos: [f64; 2],
    size: Option<[f64; 2]>,
    parent: Option<String>,
    /// 新实例的样式覆盖（TOML 文本）：新建便签一步到位（卡面、颜色），不用先放再改。
    style: Option<String>,
}

impl Command for Place {
    fn name(&self) -> &'static str {
        "place"
    }

    fn schema(&self) -> Value {
        obj("把一张卡放到白板某个区域的某个位置（区域不存在会新建）。返回实例 id。", &[("node", id("卡片 id 或标题")), ("region", id("区域 id 或名字，不写放默认白板；不存在会新建")), ("pos", pair("中心位置 [x, y]")), ("size", pair("尺寸 [w, h]，可省略")), ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标；不写放在根空间")), ("style", string("样式覆盖，主题覆盖的 TOML，如 face = \"sticky\"；可省略"))], &["node", "pos"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let node = node_id(cx.snap, &a.node)?;
        let (changes, id, region) = put(cx, node, a.region.as_deref(), a.pos, a.size, a.parent.as_deref(), a.style)?;
        Ok(Plan::write(changes, json!({ "id": id, "instance": id, "region": region })))
    }
}

/// 摆一个实例（place、attach、excerpt 共用）：放进框（parent）就跟框在同一块白板上，region 不看；没写 region 放默认白板，区域不存在就新建。
/// 返回改动、新实例 id、区域 id。
pub fn put(cx: &Cx, node: Id, region: Option<&str>, pos: [f64; 2], size: Option<[f64; 2]>, parent: Option<&str>, style: Option<String>) -> Result<(Vec<Change>, Id, Id), String> {
    let pos = super::check_pos(pos)?;
    let size = size.map(super::check_size).transpose()?;
    let (snap, region) = (cx.snap, region.unwrap_or(&cx.settings.space.default_board));
    let mut changes = Vec::new();
    let frame = parent.map(|p| super::frame(snap, p, None)).transpose()?.flatten();
    let region = if let Some(f) = frame {
        f.region
    } else if let Some(r) = snap.region_named(region) {
        // 页面上只放组件和笔迹：卡经视图出现在页面上，免得碰"空间父级 = 包含关系"那条不变式（design/views.md「页面」）。
        if r.page.is_some() {
            return Err(format!("「{}」是页面，页面上不放卡（用视图把卡显示在页面上）", r.name));
        }
        r.id
    } else {
        let r = cx.settings.space.new_board(region);
        changes.push(Change::Region { before: None, after: Some(r.clone()) });
        r.id
    };
    let id = new_id();
    changes.push(Change::Instance { before: None, after: Some(Instance { id, node, region, parent: frame.map(|f| f.id), pos, size, style, pad: None }) });
    Ok((changes, id, region))
}
