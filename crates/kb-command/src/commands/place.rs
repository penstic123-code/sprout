//! 命令 place：把一张卡放到白板某个区域的某个位置（区域不存在就新建），返回实例 id。
//! 结果里实例 id 也写在 `id` 下：batch 后面的步骤用 "$N" 引用它（例如建框再把卡挪进去，kb-app ops.rs `frame_steps`）。

use kb_domain::{Change, Id, Instance};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::node_id, spot};

pub struct Place;

#[derive(Deserialize)]
struct Args {
    node: String,
    region: Option<String>,
    /// 不写就由程序按空位排（kb-layout `room`），写了照写。
    pos: Option<[f64; 2]>,
    /// 不写 pos 时挨着哪张卡（卡 id 或标题，要在同一块区域同一层上）。
    near: Option<String>,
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
        obj("把一张卡放到白板某个区域的某个位置（区域不存在会新建）。返回实例 id。", &[("node", id("卡片 id 或标题")), ("region", id("区域 id 或名字，不写放默认白板；不存在会新建")), ("pos", pair("中心位置 [x, y]；不用给坐标，不写就自动排在空处（挤了会把挡路的往外挪）")), ("near", id("不写 pos 时挨着哪张卡（卡 id 或标题）")), ("size", pair("尺寸 [w, h]，可省略")), ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标；不写放在根空间")), ("style", string("样式覆盖，主题覆盖的 TOML，如 face = \"sticky\"；可省略"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let node = node_id(cx.snap, &a.node)?;
        let (pos, mut changes) = match a.pos {
            Some(pos) => (pos, Vec::new()),
            None => auto(cx, &a)?,
        };
        let (put_changes, id, region) = put(cx, node, a.region.as_deref(), pos, a.size, a.parent.as_deref(), a.style)?;
        changes.extend(put_changes);
        Ok(Plan::write(changes, json!({ "id": id, "instance": id, "region": region })))
    }
}

/// 没给坐标：按 `room` 找位置，和要给它让地方的兄弟（普通的挪动，和放卡同一次撤销）。区域还不存在就是空的，放在原点。
fn auto(cx: &Cx, a: &Args) -> Result<([f64; 2], Vec<Change>), String> {
    let snap = cx.snap;
    let frame = a.parent.as_deref().map(|p| super::frame(snap, p, None)).transpose()?.flatten();
    let region = frame.map(|f| f.region).or_else(|| snap.region_named(a.region.as_deref().unwrap_or(&cx.settings.space.default_board)).map(|r| r.id));
    let Some(region) = region else { return Ok(([0.0; 2], Vec::new())) };
    let parent = frame.map(|f| f.id);
    let near = a.near.as_deref().map(|n| node_id(snap, n)).transpose()?.and_then(|n| snap.instances.iter().find(|i| i.node == n && i.region == region && i.parent == parent)).map(|i| i.pos);
    let size = a.size.map(super::check_size).transpose()?.unwrap_or(cx.settings.space.slot);
    let got = spot::room_in(snap, &cx.settings.space, region, parent, near, size, &cx.busy());
    Ok((got.pos, spot::moved(snap, &got.moves)))
}

/// 摆一个实例（place、attach、excerpt 共用）：放进框（parent）就跟框在同一块白板上，region 不看；没写 region 放默认白板，区域不存在就新建。
/// 返回改动、实例 id（新建的，或从架子搬回的）、区域 id。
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
    // 卡在收集盒的架子上留着实例（board::shelved_card）：把同一个实例搬回白板，样式、大小调用方没给就用原来的；一次撤销。
    if let Some(old) = kb_domain::board::shelved_card(snap, node) {
        let after = Instance { region, parent: frame.map(|f| f.id), pos, size: size.or(old.size), style: style.or_else(|| old.style.clone()), ..old.clone() };
        changes.extend(super::move_::relocate(snap, old, after));
        return Ok((changes, old.id, region));
    }
    let id = new_id();
    changes.push(Change::Instance { before: None, after: Some(Instance { id, node, region, parent: frame.map(|f| f.id), pos, size, style, pad: None, z: None }) });
    Ok((changes, id, region))
}
