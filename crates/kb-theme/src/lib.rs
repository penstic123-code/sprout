//! 主题：读主题文件，分层合并，算出最终样式（plan.md 5.1、5.2）。
//! 外观的每个数字和颜色都从这里来；kb-scene、kb-ui 不写字面量。

pub mod color;
pub mod field;
pub mod load;
pub mod style;
pub mod theme;
pub mod watch;

pub use color::{ColorRef, Rgba, Slot};
pub use field::{Blend, Cx, Field};
pub use load::{EMBEDDED, load};
pub use style::{NodePatch, NodeStyle, ShadowStyle, StrokeStyle, Name, TapeStyle, TextStyle};
pub use theme::{Deco, Ease, EdgeStyle, Kind, Levels, Look, Lod, Palette, Part, Pencil, Shape, Skin, Theme, Transition};
pub use watch::watch;
