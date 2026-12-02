//! 皮肤的装饰图元（design/visual.md 5.2a）：一种装饰一个文件（实验室 lab/archive/old-canvas/skins/ 不再对齐，见 slots.rs）。
//! 皮肤本身（尺寸、颜色、内容槽顺序、三级缩放）全是主题数据；只有出现一种新装饰时才在这里加文件，
//! 并在 kb_theme::Decor 里加一项。装饰的尺寸都从样式字段 band 来，band 为 0 时装饰不出现。
//!
//! 钩子（都可选；坐标是屏幕像素，b 见 Geo）：
//!   rect    改主体矩形（给标签页、尾巴、背卡让位置）
//!   under   主体底色之前画（背卡）；inside 底色之后、边框之前（色带、行号槽）；over 边框之后（引号、问号、大数字）
//!   area    改内容区；claims 自己画掉的内容槽，排版时跳过（两者都能看内容）

mod backs;
mod band;
mod gutter;
pub mod mark;
mod numeral;
mod quote_mark;
pub mod wave;

pub use band::fit as band_fit;
pub use wave::{Shape, Shapes, Sound, Sounds};

use kb_theme::{Decor, Doodles, NodeStyle, Part, WaveRule};

use crate::{content::Content, draw::Rect, painter::Painter};

/// 一个节点的几何，所有装饰共用。w、h 是整个节点的大小，rect 是主体（装饰让过位置之后），r 是主体圆角。
pub struct Geo {
    pub w: f32,
    pub h: f32,
    pub k: f32,
    pub pad: f32,
    pub band: f32,
    pub rect: Rect,
    pub r: f32,
}

/// 装饰要的内容：卡上的字、主题里的线描图（问号）、功能的显示名和声音（录音卡的元信息、波形、播放进度）。
pub struct Info<'a> {
    pub content: &'a Content,
    pub doodles: &'a Doodles,
    pub kind: &'a str,
    pub sound: Sound<'a>,
    /// 主题 [wave]：录音卡波形的线宽、小点、元信息模板。
    pub wave: &'a WaveRule,
    /// 装饰内部文字的不透明度（近看 ↔ 远看交叉淡化时随 `1 - far_t` 淡出，原地编辑或远看为 0，避免双标题重影与压输入框）。
    pub text_alpha: f32,
}

pub trait Decoration: Sync {
    fn rect(&self, r: Rect, _: &Geo) -> Rect {
        r
    }
    fn under(&self, _: &mut Painter, _: &Geo, _: &NodeStyle) {}
    fn inside(&self, _: &mut Painter, _: &Geo, _: &NodeStyle, _: &Info) {}
    fn over(&self, _: &mut Painter, _: &Geo, _: &NodeStyle, _: &Info) {}
    fn area(&self, a: Rect, _: &Geo, _: &NodeStyle, _: &Info) -> Rect {
        a
    }
    fn claims(&self, _: &Geo, _: &NodeStyle, _: &Info) -> &'static [Part] {
        &[]
    }
}

struct Noop;

impl Decoration for Noop {}

pub fn of(d: Decor) -> &'static dyn Decoration {
    match d {
        Decor::Backs => &backs::Backs,
        Decor::Band => &band::Band,
        Decor::Gutter => &gutter::Gutter,
        Decor::QuoteMark => &quote_mark::QuoteMark,
        Decor::Numeral => &numeral::Numeral,
        Decor::Wave => &wave::Wave,
        Decor::TitleFill => &Noop,
    }
}
