//! 排版和编辑状态（architecture.md 第 6 节）：parley 只在这里。kb-render 用 `Typesetter` 排好字形再画，
//! kb-app 量字（`Measurer`）、编辑页的光标和选区（`Field`）用同一个排版函数，所以量的、点的、画的是同一份结果。

mod field;
pub mod fonts;
mod typeset;

pub use field::{Field, Move};
pub use typeset::{Ink, Lines, Measure, Measurer, Span, Style, Typesetter};
/// kb-render 逐个字形画时要认识排版结果的类型（字形串、装饰线）；从这里取，不另依赖 parley。
pub use parley;
