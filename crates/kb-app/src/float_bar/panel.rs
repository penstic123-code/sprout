//! 卡面面板的摆法（一个函数算出全部矩形）：上面一组卡面格子按主题列数换行，下面一行颜色（跟框走、色格、自选色入口）。
//! 坐标都相对面板左上角；调用方把它整块平移到浮条里。只算位置，不画。

use kb_scene::draw::Rect;

pub struct Panel {
    pub size: [f32; 2],
    /// 第 k 个卡面格。
    pub faces: Vec<Rect>,
    /// 调色板一行的左上角。
    pub pal: [f32; 2],
    /// 自选色入口。
    pub hue: Rect,
}

/// faces：卡面格数；cols：每行几格；cell：卡面格大小；pal：调色板一行的大小；hue：自选色入口大小；pad：格间距；sep：两组之间的空。
pub fn face_panel(faces: usize, cols: usize, cell: [f32; 2], pal: [f32; 2], hue: [f32; 2], pad: f32, sep: f32) -> Panel {
    let cols = cols.max(1);
    let rects: Vec<Rect> = (0..faces)
        .map(|k| {
            let (x, y) = ((k % cols) as f32 * (cell[0] + pad), (k / cols) as f32 * (cell[1] + pad));
            [x, y, x + cell[0], y + cell[1]]
        })
        .collect();
    let rows = faces.div_ceil(cols);
    let grid = [faces.min(cols) as f32 * (cell[0] + pad) - pad, rows as f32 * (cell[1] + pad) - pad];
    let row_h = pal[1].max(hue[1]);
    let y = grid[1] + sep;
    let hue_x = pal[0] + pad;
    Panel {
        size: [grid[0].max(hue_x + hue[0]), y + row_h],
        faces: rects,
        pal: [0.0, y + (row_h - pal[1]) / 2.0],
        hue: [hue_x, y + (row_h - hue[1]) / 2.0, hue_x + hue[0], y + (row_h + hue[1]) / 2.0],
    }
}
