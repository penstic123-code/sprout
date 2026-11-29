//! 卡面 / 子白板风格面板的摆法：上面一组选项格（卡面按列数换行，风格单行排），下面按需放一行颜色（调色板 + 可选自选色入口）。
//! 坐标都相对面板左上角；调用方把它整块平移到浮条里。只算位置，不画。

use kb_scene::draw::Rect;

pub struct Panel {
    pub size: [f32; 2],
    /// 第 k 个选项格。
    pub faces: Vec<Rect>,
    /// 调色板一行的左上角（无颜色行时为 None）。
    pub pal: Option<[f32; 2]>,
    /// 自选色入口（仅有完整色板时出现）。
    pub hue: Option<Rect>,
}

/// 卡面面板：faces 格按 cols 换行，可改色卡面下面带一行颜色 + 自选色入口。
pub fn face_panel(faces: usize, cols: usize, cell: [f32; 2], pal: Option<[f32; 2]>, hue: Option<[f32; 2]>, pad: f32, sep: f32) -> Panel {
    grid_panel(faces, cols, cell, pal, hue, pad, sep)
}

/// 子白板风格面板：styles 格排一行；支持改色时下面动态展开一行颜色（完整调色板带自选色入口，黑板三档深色不带自选色，固定材质不展开颜色行）。
pub fn style_panel(styles: usize, cell: [f32; 2], pal: Option<[f32; 2]>, hue: Option<[f32; 2]>, pad: f32, sep: f32) -> Panel {
    grid_panel(styles, styles.max(1), cell, pal, hue, pad, sep)
}

fn grid_panel(count: usize, cols: usize, cell: [f32; 2], pal: Option<[f32; 2]>, hue: Option<[f32; 2]>, pad: f32, sep: f32) -> Panel {
    let cols = cols.max(1);
    let rects: Vec<Rect> = (0..count)
        .map(|k| {
            let (x, y) = ((k % cols) as f32 * (cell[0] + pad), (k / cols) as f32 * (cell[1] + pad));
            [x, y, x + cell[0], y + cell[1]]
        })
        .collect();
    let rows = count.div_ceil(cols).max(1);
    let grid = [(count.min(cols) as f32 * (cell[0] + pad) - pad).max(0.0), (rows as f32 * (cell[1] + pad) - pad).max(0.0)];
    let Some(pal) = pal else {
        return Panel { size: grid, faces: rects, pal: None, hue: None };
    };
    let row_h = hue.map_or(pal[1], |h| pal[1].max(h[1]));
    let y = grid[1] + sep;
    let (row_w, hue_rect) = match hue {
        Some(h) => {
            let hx = pal[0] + pad;
            (hx + h[0], Some([hx, y + (row_h - h[1]) / 2.0, hx + h[0], y + (row_h + h[1]) / 2.0]))
        }
        None => (pal[0], None),
    };
    Panel {
        size: [grid[0].max(row_w), y + row_h],
        faces: rects,
        pal: Some([0.0, y + (row_h - pal[1]) / 2.0]),
        hue: hue_rect,
    }
}
