//! 快照 + 视口 + 主题 → 绘制清单（architecture.md 第 4 节）。这里不出现颜色、尺寸、时长的字面量，
//! 全部来自 kb-theme；过渡交给 kb-motion。

pub mod anchor;
pub mod basis;
pub mod board;
pub mod budget;
pub mod card_columns;
pub mod card_ink;
pub mod channel;
pub mod components;
pub mod content;
pub mod cover;
pub mod cull;
pub mod decor;
pub mod doodle;
pub mod draw;
pub mod fit;
pub mod glance;
pub mod edge;
pub mod edge_hit;
pub mod frame;
pub mod highlight;
pub mod hit;
pub mod lift;
pub mod ink;
pub mod lod;
pub mod marks;
pub mod looks;
pub mod measure;
pub mod mini;
pub mod noise;
pub mod node;
pub mod page;
pub mod painter;
pub mod paper;
pub mod path;
pub mod pencil;
pub mod proposal;
pub mod route;
pub mod sheet;
pub mod skins;
pub mod slots;
pub mod snap;
pub mod space;
pub mod surface;
pub mod tree;
pub mod tree_lines;
pub mod ui;
pub mod viewport;
pub mod walk;

pub use board::Board;
pub use draw::DrawList;
pub use ui::Ui;
pub use viewport::Viewport;
/// 聊天（kb-ui）也读 Markdown，但 kb-ui 不直接依赖 kb-domain：从这里转出同一份块模型。
pub use kb_domain::markdown;
