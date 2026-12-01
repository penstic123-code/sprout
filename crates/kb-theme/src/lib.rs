//! 主题：读主题文件，分层合并，算出最终样式（design/visual.md 5.1、5.2）。
//! 外观的每个数字和颜色都从这里来；kb-scene、kb-ui 不写字面量。

pub mod chat;
pub mod color;
pub mod doodle;
pub mod edit;
mod ai_demo;
pub mod week;
pub mod field;
pub mod ink;
pub mod load;
pub mod oklab;
pub mod me;
pub mod page;
pub mod read;
pub mod patch_text;
pub mod recall;
pub mod region;
pub mod search;
pub mod style;
pub mod theme;
pub mod type_rule;
pub mod untitled;
pub mod watch;
pub mod window;

pub use chat::ChatWidth;
pub use color::{ColorRef, Rgba, Slot};
pub use doodle::{Doodle, Doodles, Sub};
pub use edit::EditRule;
pub use week::WeekRule;
pub use ai_demo::AiDemoLook;
pub use field::{Blend, Cx, Field};
pub use ink::{Brush, Cap, Deco, DecoShape, Ink, Strokes};
pub use load::{EMBEDDED, STYLES, load, load_tweaked, load_with, style_layer};
pub use me::MeRule;
pub use read::ReadRule;
pub use recall::{DeckColor, RecallRule, SealRule, StudyRule};
pub use page::{FocusRule, PlayRule, PageEdit, PagePrint, PageRule, PageText};
pub use region::{Family, Recipe};
pub use search::SearchAt;
pub use type_rule::TypeRule;
pub use untitled::Untitled;
pub use patch_text::PatchEdit;
pub use style::{BevelStyle, Elev, WellStyle, Dash, FillMode, Font, FootStyle, LabelPatch, LabelStyle, MarkStyle, OutlineStyle, HeadingStyle, NodePatch, NodeStyle, ShadowStyle, Sides, SurfaceStyle, StrokeStyle, Name, Sym, TextStyle};
pub use theme::{Align, Brushwork, Bundle, Decor, Ease, EdgeStyle, Edges, Frame, FrameColor, FrameLine, FrameShade, FrameStroke, FrameTab, FootPart, Global, Kind, LayoutRule, Levels, FrameStack, Look, Lod, FloatBar, Mark, Part, Pencil, Skin, Spring, MotionSet, Texture, TextureKind, Theme, ToolbarNames, Transition, TreeRole, WaveRule};
pub use watch::watch;
pub use window::WindowRule;
