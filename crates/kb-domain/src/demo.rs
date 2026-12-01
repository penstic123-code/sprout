//! AI 演示板（design/ai-demo.md）：一张 `kind: ai_demo` 的枢纽卡，它的实例是一个框（实例覆盖 `frame = "ai_demo"` 选紫点描图纸）。
//! 实例在根空间但不画进主白板（kb-scene space.rs 按这里的判断滤掉），只能单独打开（kb-app camera.rs `sheet`）。"保留"把 kind 改回普通、去掉覆盖、摆到空位，
//! 它就成了一块普通子白板。"是不是演示板"只在这里判断。

use crate::{Id, Node, Snapshot};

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
