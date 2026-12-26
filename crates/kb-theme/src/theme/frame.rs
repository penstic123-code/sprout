//! 区域框（[frame]）的结构：线、阴影、页签、封面、照片。

use serde::Deserialize;
use crate::{ColorRef, Rgba};
use super::*;

/// [frame]：枢纽展开的框和收起的卡（design/space.md 规则 1–3、7；样子归这里，几何在设置 `[space]`）。
/// 展开是一张更大的纸：底色 fill、细线框 stroke（dash 是 [实, 空]，[0, 0] 是实线；hand = false 时框线不抖不出头），
/// 名字写在左上角边线外面（tab）。收起是一张纸盖满框的位置（stack）。fill、stack.back 可以写 "@soft" 之类取分支色板。
/// 尺寸、字号都是屏幕像素，不随缩放。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// 展开的框的圆角（世界单位，跟着白板缩放，同卡）。
    pub radius: f32,
    pub dash: [f32; 2],
    /// 框线：颜色可以写 "@line"（取框的区域色，没有色板取 [global] tint）；宽是屏幕像素，0 = 没有（浅槽不描边）。
    pub stroke: FrameLine,
    pub hand: bool,
    /// 底色：纸色写 "@soft"（取色板），无背景写透明（框只剩边线和名字，展开、收起、远看都不出纸）。
    pub fill: ColorRef,
    /// 没选区域色的框（fill 写的是 "@tray" 这种区域色、框却没有色板）的底色：中性米白的浅槽，不是没有背景。
    pub plain: Rgba,
    /// 展开的框选哪一档高度（[elev.<名>]，只取它的凹槽 well）：浅槽 "sink"（restyle-v3.md 1.12）。
    pub elev: String,
    /// 展开的框的角形（同 NodeStyle.corner）。
    pub corner: f32,
    /// 一道几何墨线压在展开的框上边，名字写在它上面（粗栏线）；宽 0 = 没有。收起的索引卡上那道线是 stack.rule，皮肤自己一起写。
    pub rule: FrameStroke,
    /// 展开的框的名字（屏幕像素）：编辑排版里的小号宋体栏目名；收起的纸叠写不下名字时，纸下的名字也用它（纸上写得下用卡片级的标题字）。
    #[serde(deserialize_with = "crate::style::text_style")]
    pub label: crate::TextStyle,
    pub tab: FrameTab,
    /// 框摊不摊不看框自己多大，只看里面的卡读不读得出（[lod] read，kb-scene walk.rs）。
    /// 屏幕上同时画的卡、目录卡最多几样：再展开就超的框收起，之后不再展开别的框。
    pub budget: f32,
    pub stack: FrameStack,
    /// 封面比例与线图配置（[frame.cover]）。
    pub cover: FrameCover,
    /// 待确认的新主题在白板上圈成员的淡虚线框（[frame.proposal]）。
    pub proposal: FrameProposal,
    /// 材质纹样（白板、黑板、方格纸、横线纸、软木）：画在框底上、卡下面（kb-scene surface.rs）；不写就是平纸。
    #[serde(default, deserialize_with = "crate::style::surface_style")]
    pub surface: crate::SurfaceStyle,
    /// 白板封面模式（实例覆盖 `cover`）：None = 板内首图，Some("text") = 仅文字大标题，Some("files/...") = 自定义大图（frame_for 填）。
    #[serde(skip)]
    pub cover_mode: Option<String>,
    /// 名字签前一枚固定记号（皮肤自带，不是用户挑的封面）：演示板的星芒（[frame.look.ai_demo]）。写了就压过封面线图画在那个位置。
    #[serde(default)]
    pub mark: Option<FrameMark>,
    /// 框自带的经典色档（例如黑板的墨绿 / 炭黑 / 深蓝）：非空时只认这几档，浮条只列这几枚深色。
    #[serde(default)]
    pub shades: Vec<FrameShade>,
}

/// 框皮肤自带的一档预设底色（如黑板的墨绿 / 炭黑 / 深蓝）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameShade {
    pub name: String,
    pub color: Rgba,
}

/// 框皮肤如何响应颜色：固定材质不改色、区域色板与自选色、或仅限自带的几档预设色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameColor {
    Fixed,
    Palette,
    Shades,
}

impl Frame {
    /// 这一款框皮肤是否支持改色、以及支持哪一种调色板（数据驱动，不写死样式名）。
    pub fn color_mode(&self) -> FrameColor {
        if !self.shades.is_empty() {
            FrameColor::Shades
        } else if matches!(self.fill, ColorRef::Slot(_)) || (self.stroke.width > 0.0 && matches!(self.stroke.color, ColorRef::Slot(_))) {
            FrameColor::Palette
        } else {
            FrameColor::Fixed
        }
    }

    /// 解析框底色：自带色档（黑板）只认自己的档名，其余回默认底色；区域色槽在无色板或色板名不认时回 `plain`。
    pub fn resolve_fill(&self, tint: Option<&str>, theme: &Theme) -> Rgba {
        if !self.shades.is_empty() {
            if let Some(t) = tint
                && let Some(s) = self.shades.iter().find(|s| s.name == t)
            {
                return s.color;
            }
            return theme.color(&self.fill, None);
        }
        match (tint, &self.fill) {
            (Some(t), ColorRef::Slot(_)) if theme.family(t).is_some() => theme.color(&self.fill, Some(t)),
            (_, ColorRef::Slot(_)) => self.plain,
            (tint, c) => theme.color(c, tint),
        }
    }

    /// 解析框边线色：区域色槽只在色板有效时取它，否则退回主题默认区域色（避免黑板色档名污染线框）。
    pub fn resolve_stroke(&self, tint: Option<&str>, theme: &Theme) -> Rgba {
        let valid = tint.filter(|t| theme.family(t).is_some()).or(theme.global.tint.as_deref());
        theme.color(&self.stroke.color, valid)
    }
}

/// 皮肤自带的名字签记号：[doodle] 名 + 线色（大小同封面线图 tab.glyph）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameMark {
    pub glyph: String,
    pub color: Rgba,
}

/// 提议的虚线框：线（stroke，dash 是 [实, 空]）、圆角，pad 是离成员外沿多远（屏幕像素）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameProposal {
    pub stroke: FrameStroke,
    pub dash: [f32; 2],
    pub radius: f32,
    pub pad: f32,
}

/// 区域名签（主人 2026-12-01 选样 D）：一张小白纸签写着名字，柔影托起、微微歪着，签顶中间一段半透明胶带"贴"在白板上。
/// 都跟着名字的字号缩放（世界单位）：pad = [离框左边, 字的顶边离上边]，gap = 记号和名字之间的空。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameTab {
    pub pad: [f32; 2],
    pub gap: f32,
    /// 挑过封面线图时，名字前那枚线图的边长（世界单位）。
    pub glyph: f32,
    /// 签的纸：back 纸色，back_pad = [左右, 上下] 多出的边，back_radius 圆角，elev 落影（[elev.*] 名），tilt 整张签歪几度（顺时针为正）。
    pub back: Rgba,
    pub back_pad: [f32; 2],
    pub back_radius: f32,
    pub elev: String,
    pub tilt: f32,
    /// 胶带：tape = [宽, 高]，骑在签的上边线正中；颜色是区域实色乘 tape_alpha，没有区域色时用 tape_plain；tape_tilt 胶带自己再歪几度。
    pub tape: [f32; 2],
    pub tape_alpha: f32,
    pub tape_plain: Rgba,
    pub tape_tilt: f32,
}

/// 封面图占纸高比例与名字签线图配置（[frame.cover]）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameCover {
    pub top: f32,
    pub glyphs: Vec<String>,
    pub glyph: f32,
}

/// [photo]：图解不开（文件不在、坏图，kb-render 报的）时照片卡近看图位里的占位：居中一枚线图 glyph（[doodle.<名>]），
/// 边长 size、线宽 width（屏幕像素），颜色 color。远看的照片卡这时退回纸 + 标题（kb-scene glance.rs）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Photo {
    pub glyph: String,
    pub size: f32,
    pub width: f32,
    pub color: Rgba,
    /// 还不知道图的宽高比时（文件读不出），图片槽的高 = 宽 × 它。知道比例就按比例，整张图不裁（design/canvas-objects.md「卡多高」）。
    pub ratio: f32,
    /// 图片放上白板时的宽（世界单位）：按图自己的像素（逻辑像素）定，夹在 [最小, 最大] 里——小图不缩成看不清，大图不铺满屏。
    pub drop: [f64; 2],
}

/// 框线：颜色可以引区域色（画的时候按框的色板取）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameLine {
    pub color: ColorRef,
    pub width: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStack {
    /// 封面照的占位色：图还在后台解、没到手时先铺这一块（同照片卡的空图位）。
    pub photo_fill: Rgba,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStroke {
    pub color: Rgba,
    pub width: f32,
}
