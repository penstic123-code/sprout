//! 自绘控件（architecture.md 第 2、4 节）：taffy 排版 + 命中检测 + 状态 → DrawList。
//! 不碰窗口和 GPU：输入是自己定义的小事件（input），输出是 DrawList 加"发生了什么"（event）。
//! 外观全来自 kb-theme 的 [ui.*]，过渡全交给 kb-motion；这里不出现颜色、尺寸、时长的字面量。

mod breath;
mod cursor;
pub mod event;
pub mod flow;
pub mod geom;
mod hits;
pub mod icon;
pub mod id;
pub mod input;
pub mod layout;
pub mod markdown;
mod measure;
mod paint;
pub mod parts;
mod pop;
pub mod state;
pub mod ui;
mod widgets;

pub use cursor::Cursor;
pub use event::Event;
pub use geom::Rect;
pub use hits::Layer;
pub use icon::Icon;
pub use id::Id;
pub use input::{Input, Key};
pub use kb_text::Measure;
pub use measure::fit;
pub use paint::font_of;
pub use markdown::Links;
pub use widgets::chat_list::{CardRow, ChatItem};
pub use widgets::suggest_strip::{SuggestRow, suggest_height, suggest_height_of};
pub use widgets::chips::{Chip, ChipLooks, ChipsLayout, chips_layout};
pub use widgets::demo_strip::{Step, StepMark};
pub use widgets::star_chip::star_chip_width;
pub use widgets::status_pop::PopRow;
pub use widgets::grip::Grip;
pub use widgets::navbar::NavItem;
pub use widgets::capsule::Sample;
pub use widgets::palette::{Palette, hsv_rgb, rgb_hex, rgb_hsv};
pub use widgets::search_row::Found;
pub use widgets::tree_row::TreeRow;
pub use state::UiState;
pub use ui::{Flags, Output, Response, Ui};
