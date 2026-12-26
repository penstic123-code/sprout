//! 命令 move：移动白板上的一个实例或组件（拖动松手、整理布局、四角缩放、页面上改组件大小、收集盒白板里拖出单张卡都走它）。

use std::{cmp::Ordering, collections::HashSet};

use kb_domain::{Change, Component, Id, Instance, Snapshot, Stroke, instance::AUTO_H};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Move;

#[derive(Deserialize)]
struct Args {
    /// 实例 id 或组件 id（都是 ULID，不会重）。
    instance: Id,
    pos: [f64; 2],
    /// 换到哪个框（框的实例 id）；`root` = 根空间；不写 = 不换。pos 是新空间的局部坐标。
    parent: Option<String>,
    /// 换到哪块白板的根空间（区域 id 或名字）；和框一起给时以框为准（框里的东西跟框在同一块白板上）。
    /// 为什么要它：收集盒白板里的卡、收回的子白板摆到另一块白板上，挪的是原来那个实例，不能另建一个（design/inbox.md 第 4 节）。
    region: Option<String>,
    /// 新的尺寸 [宽, 高]（世界单位，所在空间的局部坐标）；不写 = 不改。四角缩放（design/canvas-objects.md「交互」）、
    /// 页面上改组件大小（design/views.md「页面」）共用这一个参数：拖位置、改大小只有 move 一个入口。
    size: Option<[f64; 2]>,
    /// 层次：`top` = 放到最上面（拿起一张卡），`bottom` = 放到最底下（右键"放到底层"）；不写 = 不改。只动 z 时 pos 给原位置。
    z: Option<Layer>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Layer {
    Top,
    Bottom,
}

/// 把 `me` 放到全部实例和组件的最上面 / 最底下（盖不盖得到取决于位置，所以全图一起比；地图上区域会压在一起，R5）。
/// 本来就在那一头（按 (z, id) 序）就不改，免得 z 只增不减。
fn layered(snap: &Snapshot, me: (f64, Id), to: Layer) -> Option<f64> {
    let others = snap.instances.iter().map(|i| i.layer()).chain(snap.components.values().map(|c| c.layer())).filter(|k| k.1 != me.1);
    let (fold, beyond): (fn(f64, f64) -> f64, f64) = match to {
        Layer::Top => (f64::max, 1.0),
        Layer::Bottom => (f64::min, -1.0),
    };
    let want = if matches!(to, Layer::Top) { Ordering::Greater } else { Ordering::Less };
    let mut edge = None;
    let mut already = true;
    for k in others {
        already &= kb_domain::layer_cmp(me, k) == want;
        edge = Some(edge.map_or(k.0, |e| fold(e, k.0)));
    }
    edge.filter(|_| !already).map(|e| e + beyond)
}

impl Command for Move {
    fn name(&self) -> &'static str {
        "move"
    }

    fn schema(&self) -> Value {
        obj(
            "移动白板上的一个实例或组件；带 parent 就是拖进或拖出框（包含关系跟着变），带 region 就是挪到另一块白板的根空间，带 size 同时改大小。",
            &[
                ("instance", id("实例 id 或组件 id")),
                ("pos", pair("中心位置 [x, y]，是所在空间的局部坐标")),
                ("parent", id("换到哪个框（框的实例 id）；root 是根空间；不写不换")),
                ("region", id("挪到哪块白板（区域、子白板或地图的 id 或名字）；不写不换")),
                ("size", pair("新的尺寸 [宽, 高]；不写不改；[0, 0] 回到自动大小")),
                ("z", one_of("层次：top 放到最上面，bottom 放到最底下；不写不改", &["top", "bottom"])),
            ],
            &["instance", "pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = super::check_pos(a.pos)?;
        // [0, 0] = 回到自动大小（双击改大小的手柄）：宽随字、高跟内容，同没写过尺寸。
        let auto = a.size == Some([AUTO_H, AUTO_H]);
        let size = a.size.filter(|_| !auto).map(super::check_size).transpose()?;
        let me = cx.snap.instance(a.instance).map(|i| i.id);
        let to = target(cx, a.parent.as_deref(), a.region.as_deref(), me)?;
        if let Some(before) = cx.snap.components.get(&a.instance) {
            let z = a.z.and_then(|l| layered(cx.snap, before.layer(), l)).unwrap_or(before.z);
            let mut after = Component { pos, size: size.or(before.size), z, ..before.clone() };
            if let Some((parent, region)) = to {
                after.parent = parent;
                after.region = region.unwrap_or(after.region);
            }
            return Ok(Plan::write(vec![Change::Component { before: Some(before.clone()), after: Some(after) }], json!({ "instance": a.instance })));
        }
        let before = cx.snap.instance(a.instance).ok_or("找不到实例或组件")?;
        let (parent, region) = to.unwrap_or((before.parent, None));
        let region = region.unwrap_or(before.region);
        if cx.snap.regions.get(&region).is_some_and(|r| r.page.is_some()) {
            return Err("页面上不放卡（用视图把卡显示在页面上）".into());
        }
        let z = a.z.and_then(|l| layered(cx.snap, before.layer(), l)).or(before.z);
        let size = if auto { None } else { size.or(before.size) };
        let after = Instance { pos, size, parent, region, z, ..before.clone() };
        Ok(Plan::write(relocate(cx.snap, before, after), json!({ "instance": a.instance })))
    }
}

/// 落到哪：（框，区域）。框 = 那个框（区域跟框）；`root` = 根空间（区域给了就换，没给不换）；只给区域 = 那块白板（target.rs 认，
/// 子白板或地图就是进那个框）。不建东西：认不出就报错。
fn target(cx: &Cx, parent: Option<&str>, region: Option<&str>, me: Option<Id>) -> Result<Option<(Option<Id>, Option<Id>)>, String> {
    let snap = cx.snap;
    let space = region.map(|r| crate::target::find(snap, cx.settings, r)?.ok_or_else(|| crate::target::unknown(r))).transpose()?;
    Ok(match parent {
        Some(p) => Some(match frame(snap, p, me)? {
            Some(f) => (Some(f.id), Some(f.region)),
            None => (None, space.map(|s| s.region())),
        }),
        None => match space {
            // 叫的是框（子白板 / 地图）：照 parent 那条认，免得放进自己里面。
            Some(s) => Some(match s.parent() {
                Some(f) => (Some(frame(snap, &f.to_string(), me)?.map_or(f, |x| x.id)), Some(s.region())),
                None => (None, Some(s.region())),
            }),
            None => None,
        },
    })
}

/// 实例搬家（move、unplace 收回子白板共用）：实例本身改成 after；换了区域时，一层层往里的子实例、挂在它们上面的组件和笔迹
/// 跟着换区域（父级和局部坐标不变，所以排版、嵌套都在）。不变式：框里的东西和框在同一块白板上（design/space.md）。
pub fn relocate(snap: &Snapshot, before: &Instance, after: Instance) -> Vec<Change> {
    let region = after.region;
    let mut changes = vec![Change::Instance { before: Some(before.clone()), after: Some(after) }];
    if region == before.region {
        return changes;
    }
    let mut under: HashSet<Id> = HashSet::from([before.id]);
    // 父级总是先于子级进集合：反复扫到不再长（层数很浅，个人库毫秒级）。
    loop {
        let more: Vec<&Instance> = snap.instances.iter().filter(|i| !under.contains(&i.id) && i.parent.is_some_and(|p| under.contains(&p))).collect();
        if more.is_empty() {
            break;
        }
        for i in more {
            under.insert(i.id);
            changes.push(Change::Instance { before: Some(i.clone()), after: Some(Instance { region, ..i.clone() }) });
        }
    }
    let inside = |p: Option<Id>| p.is_some_and(|p| under.contains(&p));
    changes.extend(snap.components.values().filter(|c| inside(c.parent)).map(|c| Change::Component { before: Some(c.clone()), after: Some(Component { region, ..c.clone() }) }));
    changes.extend(snap.strokes.values().filter(|t| inside(t.parent)).map(|t| Change::Stroke { before: Some(t.clone()), after: Some(Stroke { region, ..t.clone() }) }));
    changes
}

/// `parent` 参数（move、place 共用）→ 框的实例；`root` = 根空间（None）。
/// 拒绝框是 `me` 自己或在 `me` 里面：实例的父级不能成环（不管是不是节点的第一个实例，包含关系查不到这种环）。
pub fn frame<'a>(snap: &'a Snapshot, p: &str, me: Option<Id>) -> Result<Option<&'a Instance>, String> {
    if p == "root" {
        return Ok(None);
    }
    let f = p.parse::<Id>().ok().and_then(|id| snap.instance(id)).ok_or("找不到这个框")?;
    if kb_layout::space::ancestors(snap, f.id).any(|x| Some(x.id) == me) {
        return Err("不能放进自己里面的框".into());
    }
    Ok(Some(f))
}
