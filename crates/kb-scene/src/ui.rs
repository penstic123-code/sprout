//! 界面传给白板的临时状态（选中、拖动中的偏移、框选框、正在编辑谁），以及白板回给界面的编辑框位置。
//! 这些都不是数据：不进快照、不写库，松手 / 保存时才由 kb-app 发命令。

use std::collections::HashSet;

use kb_domain::Id;

use crate::draw::{Color, Point, Rect};

pub struct Ui<'a> {
    /// 鼠标的屏幕位置（不在白板上或在拖动时为 None）。
    pub cursor: Option<Point>,
    pub selected: &'a HashSet<Id>,
    /// 选中的实例被拖走的距离，世界单位；松手前只是预览。
    pub drag: [f64; 2],
    /// 框选的框，屏幕像素。
    pub marquee: Option<Rect>,
    pub editing: Option<Id>,
}

/// 一段文字该出现的位置和样子（屏幕像素）。
pub struct Slot {
    pub rect: Rect,
    pub size: f32,
    pub color: Color,
}

/// 编辑中的卡片：输入框盖在 title、body 两块上。
pub struct EditBox {
    pub card: Rect,
    pub title: Slot,
    pub body: Slot,
}
