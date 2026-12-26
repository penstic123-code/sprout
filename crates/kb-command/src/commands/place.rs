//! 命令 place：把一张卡放到一块白板（区域、子白板或地图）的某个位置，返回实例 id。白板按 target.rs 认，认不出就报错；
//! 只有明说 `new` 时才新建一块同名区域。
//! 结果里实例 id 也写在 `id` 下：batch 后面的步骤用 "$N" 引用它（例如建框再把卡挪进去，kb-app ops.rs `frame_steps`）。

use kb_domain::{board::Space, Change, Id, Instance};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::node_id, spot, target};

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
    /// region 认不出时新建一块叫这个名字的区域（只在用户明说要一块新白板时；认得出就照常放进那块）。
    #[serde(default)]
    new: bool,
    /// 新实例的样式覆盖（TOML 文本）：新建便签一步到位（卡面、颜色），不用先放再改。
    style: Option<String>,
}

impl Command for Place {
    fn name(&self) -> &'static str {
        "place"
    }

    fn schema(&self) -> Value {
        obj("把一张卡放到一块白板的某个位置。返回实例 id。", &[("node", id("卡片 id 或标题")), ("region", id("白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块；认不出会报错")), ("new", boolean("region 认不出时新建这个名字的区域；只在用户明说要新白板时用")), ("pos", pair("中心位置 [x, y]；不用给坐标，不写就自动排在空处（挤了会把挡路的往外挪）")), ("near", id("不写 pos 时挨着哪张卡（卡 id 或标题）")), ("size", pair("尺寸 [w, h]，可省略")), ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标；不写放在根空间")), ("style", string("样式覆盖，主题覆盖的 TOML，如 face = \"sticky\"；可省略"))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let node = node_id(cx.snap, &a.node)?;
        let (space, mut changes) = match (a.new, a.region.as_deref()) {
            (true, Some(name)) if a.parent.is_none() && target::find(cx.snap, cx.settings, name)?.is_none() => {
                let r = target::new_region(cx, name);
                (Space::Root(r.id), vec![Change::Region { before: None, after: Some(r) }])
            }
            _ => target::space(cx, a.region.as_deref(), a.parent.as_deref())?,
        };
        let pos = match a.pos {
            Some(pos) => pos,
            None => {
                let (pos, moves) = auto(cx, &a, node, space)?;
                changes.extend(moves);
                pos
            }
        };
        let (put_changes, id) = put(cx, node, space, pos, a.size, a.style)?;
        changes.extend(put_changes);
        Ok(Plan::write(changes, json!({ "id": id, "instance": id, "region": space.region() })))
    }
}

/// 没给坐标：按 `room` 在这块白板这一层找位置，和要给它让地方的兄弟（普通的挪动，和放卡同一次撤销）。
fn auto(cx: &Cx, a: &Args, node: kb_domain::Id, space: Space) -> Result<([f64; 2], Vec<Change>), String> {
    let snap = cx.snap;
    let (region, parent) = (space.region(), space.parent());
    let near = a.near.as_deref().map(|n| node_id(snap, n)).transpose()?.and_then(|n| snap.instances.iter().find(|i| i.node == n && i.region == region && i.parent == parent)).map(|i| i.pos).or_else(|| target::near(cx, space));
    // 这张卡放上去多大：按它的内容量（同一批里刚建的卡在工作快照里，也量得到）。
    let size = a.size.map(super::check_size).transpose()?;
    let size = cx.geo().ruler(snap).card(&Instance { id: node, node, region, parent, pos: [0.0; 2], size, style: a.style.clone(), pad: None, z: None });
    let got = spot::room_in(snap, cx.geo(), region, parent, near, size, &cx.busy());
    Ok((got.pos, spot::moved(snap, &got.moves)))
}

/// 摆一个实例（place、attach、excerpt、nest_board 共用）：白板由调用方先经 target.rs 认好。返回改动、实例 id（新建的，或从架子搬回的）。
pub fn put(cx: &Cx, node: Id, space: Space, pos: [f64; 2], size: Option<[f64; 2]>, style: Option<String>) -> Result<(Vec<Change>, Id), String> {
    let pos = super::check_pos(pos)?;
    let size = size.map(super::check_size).transpose()?;
    let (region, parent) = (space.region(), space.parent());
    // 卡在收集盒的架子上留着实例（board::shelved_card）：把同一个实例搬回白板，样式、大小调用方没给就用原来的；一次撤销。
    if let Some(old) = kb_domain::board::shelved_card(cx.snap, node) {
        let after = Instance { region, parent, pos, size: size.or(old.size), style: style.or_else(|| old.style.clone()), ..old.clone() };
        return Ok((super::move_::relocate(cx.snap, old, after), old.id));
    }
    let id = new_id();
    Ok((vec![Change::Instance { before: None, after: Some(Instance { id, node, region, parent, pos, size, style, pad: None, z: None }) }], id))
}
