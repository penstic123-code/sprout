//! 命令 make_room（"让开"钮，design/map.md 第 8 节）：一块区域压到了同一空间的兄弟，把兄弟沿压过来的方向往外推，
//! 正好推开（加 `[space] pad`）；被推的再压到别人就接着推，推到框的外层也一样。一批普通的 `move`，一次撤销；没压着就什么也不做。

use serde::Deserialize;
use serde_json::{json, Value};

use kb_layout::{room, space::Spaces};

use crate::{command::*, spot};
use kb_domain::Id;

pub struct MakeRoom;

#[derive(Deserialize)]
struct Args {
    frame: Id,
}

impl Command for MakeRoom {
    fn name(&self) -> &'static str {
        "make_room"
    }

    fn schema(&self) -> Value {
        obj("让开：这块区域压着同一层的兄弟时，把兄弟往外推开（保持相对位置，可撤销）。", &[("frame", id("区域（框）的实例 id"))], &["frame"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        let f = snap.instance(a.frame).ok_or("找不到这块区域")?;
        let spaces = Spaces::of(snap, cx.settings.space.geometry());
        let levels = spot::levels(snap, &spaces, f.region, f.parent);
        let moves = room::make_room(&levels, 0, f.id, cx.settings.space.pad, &cx.busy());
        Ok(Plan::write(spot::moved(snap, &moves), json!({ "moved": moves.len() })))
    }
}
