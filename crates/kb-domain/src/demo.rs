//! AI 演示板（design/ai-demo.md）：一张 `kind: ai_demo` 的枢纽卡，它的实例是一个框（实例覆盖 `frame = "ai_demo"` 选紫点描图纸）。
//! 实例在根空间但不画进主白板（kb-scene space.rs 按这里的判断滤掉），只能经相机路径打开。"保留"把 kind 改回普通、去掉覆盖、摆到空位，
//! 它就成了一块普通子白板。"是不是演示板"只在这里判断。

use crate::{Id, Instance, Node, Snapshot};

/// 演示板枢纽卡的 kind。
pub const KIND: &str = "ai_demo";

/// 这张卡是不是一块还没保留的演示板。
pub fn is_demo(node: &Node) -> bool {
    node.kind == KIND
}

/// 演示板 board（枢纽卡）还没保留、没拿掉时，它的框实例。
pub fn frame(snap: &Snapshot, board: Id) -> Option<Id> {
    let node = snap.nodes.get(&board).filter(|n| is_demo(n))?;
    snap.instances.iter().find(|i| i.node == node.id).map(|i| i.id)
}

/// 主白板上看不见的实例：根空间里的演示板框，和直接摆在它里面的卡。命令层读根空间（找空位、数白板上的卡）按它滤掉，
/// 和 kb-scene `space.rs` 不画它是同一件事。
pub fn hidden(snap: &Snapshot, i: &Instance) -> bool {
    let board = |f: Id| snap.instance(f).is_some_and(|f| f.parent.is_none() && snap.nodes.get(&f.node).is_some_and(is_demo));
    board(i.id) || i.parent.is_some_and(board)
}
