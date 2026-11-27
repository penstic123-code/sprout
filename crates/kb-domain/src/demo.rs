//! AI 演示板（design/ai-demo.md）：一张 `kind: ai_demo` 的枢纽卡，它的实例是一个框（实例覆盖 `frame = "ai_demo"` 选紫点描图纸）。
//! 实例在根空间但不画进主白板（kb-scene space.rs 按这里的判断滤掉），只能经相机路径打开。"保留"把 kind 改回普通、去掉覆盖、摆到空位，
//! 它就成了一块普通子白板。"是不是演示板"只在这里判断。

use crate::Node;

/// 演示板枢纽卡的 kind。
pub const KIND: &str = "ai_demo";

/// 这张卡是不是一块还没保留的演示板。
pub fn is_demo(node: &Node) -> bool {
    node.kind == KIND
}
