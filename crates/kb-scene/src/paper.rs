//! 纸面：底色 + 底纹（[global] texture），同实验室 lab/paper.js。
//! 底纹钉在世界坐标上，拖动时跟着走；方格、点阵、横线随缩放在一倍到两倍之间循环，
//! 远看近看密度都差不多。纸的质感（扫描纸纹）只铺在纸卡上（painter.rs 的 grain），桌面不铺。

use kb_theme::{Texture, TextureKind};

use crate::draw::{Paint, Point, Prim, Rect, Tile};

/// origin：世界原点在屏幕上的位置。
pub fn paint(out: &mut Vec<Prim>, t: &Texture, screen: Rect, origin: Point, zoom: f32, dpr: f32) {
    let tile = match t.kind {
        TextureKind::None => return,
        TextureKind::Grid => Tile::Grid(t.spacing),
        TextureKind::Dots => Tile::DotGrid(t.spacing),
        TextureKind::Lines => Tile::Lines(t.spacing),
    };
    let mut scale = zoom;
    while scale < 1.0 {
        scale *= 2.0;
    }
    while scale >= 2.0 {
        scale /= 2.0;
    }
    let [x0, y0, x1, y1] = screen;
    let rings = vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]];
    out.push(Prim::Area { rings, paint: Paint::Tile { tile, color: t.color.0, anchor: origin, scale: scale * dpr } });
}
