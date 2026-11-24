//! 排版：一行或一列，每项固定长度或按比例分剩余空间。用 taffy 的 flexbox 算，
//! 所有数字（间距、内边距、长度）由调用方从主题里取了传进来。

use taffy::{AvailableSpace, Dimension, Display, FlexDirection, LengthPercentage, NodeId, Style, TaffyTree};

use crate::geom::{self, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// 主轴方向固定这么长。
    Fixed(f32),
    /// 按比例分剩下的长度。
    Grow(f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Stack {
    pub axis: Axis,
    pub gap: f32,
    pub padding: f32,
}

/// 把 area 按 spec 切给 items；副轴方向每项占满。返回每项的矩形。
pub fn stack(area: Rect, spec: Stack, items: &[Item]) -> Vec<Rect> {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let row = spec.axis == Axis::Row;
    let kids: Vec<NodeId> = items
        .iter()
        .map(|item| {
            let (main, grow) = match *item {
                Item::Fixed(len) => (Dimension::length(len), 0.0),
                Item::Grow(g) => (Dimension::length(0.0), g),
            };
            let size = if row { taffy::Size { width: main, height: Dimension::auto() } } else { taffy::Size { width: Dimension::auto(), height: main } };
            tree.new_leaf(Style { size, flex_grow: grow, flex_shrink: if grow > 0.0 { 1.0 } else { 0.0 }, ..Style::default() }).expect("taffy 叶子")
        })
        .collect();
    let pad = LengthPercentage::length(spec.padding);
    let root = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: if row { FlexDirection::Row } else { FlexDirection::Column },
                size: taffy::Size { width: Dimension::length(geom::width(area)), height: Dimension::length(geom::height(area)) },
                gap: taffy::Size { width: LengthPercentage::length(spec.gap), height: LengthPercentage::length(spec.gap) },
                padding: taffy::Rect { left: pad, right: pad, top: pad, bottom: pad },
                ..Style::default()
            },
            &kids,
        )
        .expect("taffy 根");
    tree.compute_layout(root, taffy::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent }).expect("taffy 排版");
    kids.iter()
        .map(|k| {
            let l = tree.layout(*k).expect("taffy 结果");
            let [x, y] = [area[0] + l.location.x, area[1] + l.location.y];
            [x, y, x + l.size.width, y + l.size.height]
        })
        .collect()
}
