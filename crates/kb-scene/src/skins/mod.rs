//! 皮肤的装饰图元（design/visual.md 5.2a）：一种装饰一个文件，和实验室 lab/skins/ 一一对应。
//! 皮肤本身（尺寸、颜色、内容槽顺序、三级缩放）全是主题数据；只有出现一种新装饰时才在这里加文件，
//! 并在 kb_theme::Decor 里加一项。装饰的尺寸都从样式字段 band 来，band 为 0 时装饰不出现。
//!
//! 钩子（都可选；坐标是屏幕像素，b 见 Geo）：
//!   rect    改主体矩形（给标签页、尾巴、背卡让位置）
//!   top / bottom  沿上边（左→右）/ 下边（右→左）走时往轮廓里插几何（标签页、缺口、尾巴）
//!   under   主体底色之前画（背卡）；inside 底色之后、边框之前（色带、照片窗、横线）；over 边框之后（胶带、丝带、引号）
//!   area    改内容区；claims 自己画掉的内容槽，排版时跳过

mod backs;
mod band;
mod frame;
mod gutter;
mod perforation;
mod quote_mark;
mod ribbon;
mod ring;
mod rules;
mod tab;
mod tail;
mod tape;

use kb_theme::{Decor, NodeStyle, Part};

use crate::{content::Content, draw::Rect, painter::Painter, path::Contour};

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

/// 装饰画字时要的内容。
pub struct Info<'a> {
    pub content: &'a Content,
    pub kind_name: &'a str,
}

pub trait Decoration: Sync {
    fn rect(&self, r: Rect, _: &Geo) -> Rect {
        r
    }
    fn top(&self, _: &mut Contour, _: &Geo) {}
    fn bottom(&self, _: &mut Contour, _: &Geo) {}
    fn under(&self, _: &mut Painter, _: &Geo, _: &NodeStyle) {}
    fn inside(&self, _: &mut Painter, _: &Geo, _: &NodeStyle, _: &Info) {}
    fn over(&self, _: &mut Painter, _: &Geo, _: &NodeStyle) {}
    fn area(&self, a: Rect, _: &Geo) -> Rect {
        a
    }
    fn claims(&self, _: &Geo) -> &'static [Part] {
        &[]
    }
}

pub fn of(d: Decor) -> &'static dyn Decoration {
    match d {
        Decor::Backs => &backs::Backs,
        Decor::Band => &band::Band,
        Decor::Frame => &frame::Frame,
        Decor::Gutter => &gutter::Gutter,
        Decor::Perforation => &perforation::Perforation,
        Decor::QuoteMark => &quote_mark::QuoteMark,
        Decor::Ribbon => &ribbon::Ribbon,
        Decor::Ring => &ring::Ring,
        Decor::Rules => &rules::Rules,
        Decor::Tab => &tab::Tab,
        Decor::Tail => &tail::Tail,
        Decor::Tape => &tape::Tape,
    }
}
