//! DrawList → vello → wgpu 纹理（plan.md 5.4）。不认识节点、关系、主题。

pub mod capture;
mod crew;
pub mod device;
pub mod encode;
mod glyphs;
mod images;
pub mod readback;
pub mod renderer;
pub mod source;
pub mod text;
pub mod tiles;
mod urgent;

pub use images::Images;
pub use renderer::{Renderer, Split};
pub use urgent::urgent;
