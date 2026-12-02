//! 白板工具条上方弹出的小纸（kb-ui 画，design/ink.md「工具条」）：已选中的画笔、贴纸、橡皮擦再点一次弹出。
//! 画笔：一排画笔样条；五个常用色点（`[stroke] quick`）+ "更多颜色"钮 + 粗细滑杆；透明度滑杆；"更多颜色"就地展开调色板（其余颜色、明度几档、最近用色、取色器，kb-ui palette.rs）；最下一排收藏的笔 + "＋"。
//! 选的笔和颜色就是开机默认（写 `[pen] default_brush / default_color`，设置页不再有这一节，见 sketch.rs `pick`）。
//! 贴纸：一排贴纸 + 同样的色点行（同样展开调色板）。橡皮擦：一条大小滑杆。没有文字。
//! 只摆控件、把点了什么变成意图（`Pick`，交给 sketch.rs）；值在 Sketcher 和 pen.rs，样子在 [ui.ink_pop] [ui.ink_pick] [ui.ink_fav] [ui.palette*] [ui.slider*]。

use kb_scene::{
    draw::{Color, Prim, Rect},
    ink::paint,
    pencil,
    ui::InkTool,
};
use kb_theme::{Brush, Rgba, Theme};
use kb_ui::{Event, Flags, Icon, Palette, Ui, hsv_rgb, id::Id as UiId, rgb_hex, rgb_hsv};

use crate::measure::Measure;

use crate::{pen::Favorite, sketch::Sketcher};

/// 手绘工具这边点了什么（工具条换工具、小纸里的画笔 / 贴纸 / 颜色 / 滑杆 / 收藏），都交给 `Sketcher::pick`。
pub enum Pick {
    Tool(InkTool),
    Brush(String),
    Deco(String),
    /// 色板名或 "#rrggbb"；None = 画笔自己的颜色。第二个为真 = 选定了（拖自选色时拖动中为假，松手为真，记进最近用色）。
    Color(Option<String>, bool),
    /// 当前画笔的粗细倍数、透明度倍数，橡皮擦半径（逻辑像素）；第二个为真 = 松手，存进设置。
    Size(f32, bool),
    Alpha(f32, bool),
    Eraser(f32, bool),
    /// 换成第几支收藏的笔；把当前这支收藏起来；删掉第几支。
    Favorite(usize),
    AddFavorite,
    Unfavorite(usize),
}

fn id(name: &str) -> UiId {
    UiId::new("ink_pop").part(name)
}


/// 一种画笔的样条图元：用它自己的配方画（粗细乘 size），颜色按笔迹同一条规则解（paint::ink），透明度乘配方的 alpha 和 alpha。
pub fn sample(theme: &Theme, brush: &str, color: Option<&str>, size: f32, alpha: f32, r: Rect, d: f32, seed: u64) -> Vec<Prim> {
    let mut out = Vec::new();
    if let Some(b) = theme.brush.get(brush) {
        let [cr, cg, cb, ca] = paint::ink(theme, color, b.color).0;
        pencil::sample(&mut out, r, &Brush { width: b.width * size, ..*b }, [cr, cg, cb, ca * b.alpha * alpha], d, seed);
    }
    out
}

/// 调色板的格子：第一排是 [stroke] colors（"ink" = 画笔自己的颜色，存 None；其余存色板名、画线色，换调色板跟着变），
/// 下面每个 [stroke] shades 一排：墨那一列从 neutral 出发，其余从色板实色，存成 "#rrggbb"。列数 = colors 的个数。
fn swatches(theme: &Theme, sk: &Sketcher) -> Vec<(Option<String>, Color)> {
    let st = &theme.stroke;
    let own = theme.brush.get(&sk.brush).map_or(st.neutral, |b| b.color);
    let key = |n: &String| Some(n.clone()).filter(|n| n != "ink");
    let mut out: Vec<(Option<String>, Color)> = st.colors.iter().map(|n| (key(n), paint::ink(theme, key(n).as_deref(), own).0)).collect();
    let srcs: Vec<Rgba> = st.colors.iter().map(|n| theme.palette.get(n).and_then(|p| p.get("solid")).unwrap_or(st.neutral)).collect();
    for shade in &st.shades {
        out.extend(srcs.iter().map(|s| shade.apply(*s)).map(|c| (Some(rgb_hex([c.0[0], c.0[1], c.0[2]])), c.0)));
    }
    out
}

/// 色板名 → 笔里存的颜色键（"ink" = 画笔自己的颜色，存 None）。
fn quick_key(name: &str) -> Option<String> {
    Some(name.to_string()).filter(|n| n != "ink")
}

/// 格子在 [x0, x0 + n 格) 里第 k 格。
fn row(x0: f32, y: f32, k: usize, c: [f32; 2], pad: f32) -> Rect {
    let x = x0 + k as f32 * (c[0] + pad);
    [x, y, x + c[0], y + c[1]]
}

/// 贴纸按钮里画的就是这张贴纸本身（同一个 paint::stroke，带当前颜色）：横轴取按钮里放得下的最长，居中。
fn deco_sample(theme: &Theme, name: &str, color: Option<&str>, r: Rect, d: f32) -> Vec<Prim> {
    let Some(deco) = theme.deco.get(name) else { return Vec::new() };
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    // 细长的（纸胶带、邮戳）斜着放，借对角线的长度，不缩成一根细条。
    let slant = deco.aspect < theme.stroke.deco_slant;
    let len = if slant { w.min(h) * theme.stroke.deco_slant_len } else { w.min(h / deco.aspect.max(1e-3)) * theme.stroke.deco_fit };
    let (cx, cy) = (((r[0] + r[2]) / 2.0) as f64, ((r[1] + r[3]) / 2.0) as f64);
    let half = len as f64 / 2.0;
    let (hx, hy) = if slant { (half * std::f64::consts::FRAC_1_SQRT_2, -half * std::f64::consts::FRAC_1_SQRT_2) } else { (half, 0.0) };
    let view = kb_scene::Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr: d as f64, size: [0.0, 0.0] };
    let k = d as f64;
    let mut s = kb_domain::Stroke::new(kb_domain::Id(0), kb_domain::Id(0), &deco.brush, vec![[(cx - hx) / k, (cy - hy) / k, 1.0], [(cx + hx) / k, (cy + hy) / k, 1.0]]);
    (s.deco, s.color) = (Some(name.to_string()), color.map(str::to_string));
    let mut out = Vec::new();
    paint::stroke(&mut out, &s, &s.points, theme, &view, 1.0, 1.0, None);
    out
}

#[derive(Default)]
pub struct InkPop {
    /// 调色板展开着。
    palette: bool,
    /// 自选色此刻的 HSV（展开调色板时取当前颜色）。
    hsv: [f32; 3],
    /// "更多颜色"悬停签量字用。
    measure: Measure,
}

impl InkPop {
    /// 截图用：调色板展开。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn expand(&mut self, theme: &Theme, sk: &Sketcher) {
        self.palette = true;
        self.hsv = current_hsv(theme, sk);
    }

    pub fn close(&mut self) {
        self.palette = false;
    }

    /// 压在工具条 bar 上方、水平居中；返回小纸的矩形（编辑页拿它挡住页上的笔）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, bar: Rect, d: f32, t: InkTool, sk: &Sketcher) -> Rect {
        let pad = theme.ui_style("ink_pop", &[]).padding * d;
        let st = &theme.stroke;
        let dot = ui.size("ink_dot");
        let slider_h = ui.size("slider_knob")[1].max(dot[1] / 2.0);
        let fav = ui.size("ink_fav");
        let (pick, items) = match t {
            InkTool::Brush => (ui.size("ink_pick"), st.brushes.len()),
            InkTool::Deco => (ui.size("icon_button"), st.decos.len()),
            _ => ([0.0, 0.0], 0),
        };
        let grid = swatches(theme, sk);
        let recent: Vec<Color> = sk.pen.recent.iter().map(|c| paint::ink(theme, Some(c), st.neutral).0).collect();
        let key = sk.color.as_deref();
        let selected = grid.iter().position(|(k, _)| k.as_deref() == key).or_else(|| sk.pen.recent.iter().position(|c| Some(c.as_str()) == key).map(|i| grid.len() + i));
        let cells: Vec<Color> = grid.iter().map(|(_, c)| *c).collect();
        let pal = Palette { cells: &cells, cols: st.colors.len(), recent: &recent, selected, custom: Some(self.hsv) };
        let pal_size = if self.palette { ui.palette_size(&pal) } else { [0.0, 0.0] };
        let span = |n: usize, c: [f32; 2]| c[0] * n as f32 + pad * n.saturating_sub(1) as f32;
        // 画笔一排；贴纸多，每排 deco_cols 个、折行。
        let cols = if t == InkTool::Deco { (st.deco_cols as usize).clamp(1, items.max(1)) } else { items };
        let rows = items.div_ceil(cols.max(1));
        // 版面：从上往下一排排，各排的高度和宽度先量好，纸宽取最宽的那排。
        let favs = sk.pen.favorites.len();
        // 收藏那排按收满算宽，加收藏时纸不跟着变宽；橡皮擦只有一条滑杆，取最窄。
        let fav_w = if t == InkTool::Brush { span(st.favorites as usize, fav) + pad + fav[1] } else { 0.0 };
        // 色点行：常用色点 + "更多颜色"钮，画笔再接粗细滑杆（至少留 3 个点宽）。
        let quick = &st.quick;
        let dots_w = span(quick.len() + 1, dot);
        let color_w = dots_w + if t == InkTool::Brush { pad + dot[0] * 3.0 } else { 0.0 };
        let inner = span(cols, pick).max(pal_size[0]).max(fav_w).max(color_w);
        let mut h = 0.0;
        let mut add = |rh: f32| {
            let y = h;
            h += rh + pad;
            y
        };
        let (y_items, y_color, y_alpha, y_pal, y_fav) = match t {
            InkTool::Brush => (add(pick[1]), add(dot[1]), add(slider_h), self.palette.then(|| add(pal_size[1])), Some(add(fav[1]))),
            InkTool::Deco => (add(span(rows, [pick[1], 0.0])), add(dot[1]), 0.0, self.palette.then(|| add(pal_size[1])), None),
            _ => (0.0, add(slider_h), 0.0, None, None),
        };
        let (w, h) = (inner + pad * 2.0, h + pad);
        let x0 = (bar[0] + bar[2] - w) / 2.0;
        let r = [x0, bar[1] - pad - h, x0 + w, bar[1] - pad];
        ui.pop(id("pop"), None, |ui| {
            ui.surface(id("bg"), r, "ink_pop");
            let (lx, top) = (r[0] + pad, r[1] + pad);
            let rx = r[2] - pad;
            if t == InkTool::Eraser {
                let [lo, hi] = st.eraser_range;
                ui.slider(id("eraser"), [lx, top + y_color, rx, top + y_color + slider_h], (sk.pen.eraser(theme) - lo) / (hi - lo), false);
                ui.claim(r);
                return r;
            }
            let ix = r[0] + (w - span(cols, pick)) / 2.0;
            let inset = theme.ui_style("ink_pick", &[]).padding * d;
            for k in 0..items {
                let c = row(ix, top + y_items + (k / cols) as f32 * (pick[1] + pad), k % cols, pick, pad);
                if t == InkTool::Brush {
                    let name = &st.brushes[k];
                    let b = [c[0] + inset, c[1] + inset, c[2] - inset, c[3] - inset];
                    let prims = sample(theme, name, key, sk.pen.size(name, theme), sk.pen.alpha(name, theme), b, d, k as u64);
                    ui.stroke_button(id(&format!("item:{name}")), c, "ink_pick", prims, Flags { selected: *name == sk.brush, disabled: false });
                } else {
                    let name = &st.decos[k];
                    ui.stroke_button(id(&format!("item:{name}")), c, "icon_button", deco_sample(theme, name, key, c, d), Flags { selected: *name == sk.deco, disabled: false });
                }
            }
            // 常用色点一排，后面"更多颜色"钮；画笔时右边是粗细滑杆，下一排透明度滑杆（和粗细对齐）。
            let own = theme.brush.get(&sk.brush).map_or(st.neutral, |b| b.color);
            for (k, name) in quick.iter().enumerate() {
                let c = row(lx, top + y_color, k, dot, pad);
                ui.swatch(id(&format!("quick:{k}")), c, paint::ink(theme, quick_key(name).as_deref(), own).0, Flags { selected: quick_key(name).as_deref() == key, disabled: false });
            }
            let more = row(lx, top + y_color, quick.len(), dot, pad);
            ui.icon_button(id("more"), more, Icon::More, Flags { selected: self.palette, disabled: false });
            ui.hover_tag(id("more").part("tag"), more, [(more[0] + more[2]) / 2.0, more[1] - pad / 2.0], theme.toolbar.tag("more_colors"), "toolbar_tag", &mut self.measure);
            if t == InkTool::Brush {
                let sx = lx + dots_w + pad;
                let cy = top + y_color + dot[1] / 2.0;
                let ([slo, shi], [alo, ahi]) = (st.size_range, st.alpha_range);
                ui.slider(id("size"), [sx, cy - slider_h / 2.0, rx, cy + slider_h / 2.0], (sk.pen.size(&sk.brush, theme) - slo) / (shi - slo), false);
                ui.slider(id("alpha"), [sx, top + y_alpha, rx, top + y_alpha + slider_h], (sk.pen.alpha(&sk.brush, theme) - alo) / (ahi - alo), false);
            }
            if let Some(y) = y_pal {
                ui.palette(id("palette"), [r[0] + (w - pal_size[0]) / 2.0, top + y], &pal);
            }
            if let Some(y) = y_fav {
                let fi = theme.ui_style("ink_fav", &[]).padding * d;
                for (k, f) in sk.pen.favorites.iter().enumerate() {
                    let c = row(lx, top + y, k, fav, pad);
                    let b = [c[0] + fi, c[1] + fi, c[2] - fi, c[3] - fi];
                    let on = f.brush == sk.brush && f.color.as_deref() == key && f.size == sk.pen.size(&f.brush, theme) && f.alpha == sk.pen.alpha(&f.brush, theme);
                    ui.stroke_button(id(&format!("fav:{k}")), c, "ink_fav", sample(theme, &f.brush, f.color.as_deref(), f.size, f.alpha, b, d, k as u64), Flags { selected: on, disabled: false });
                }
                // "＋"跟在收藏后面；满了就灰掉（右键删一个再加）。
                let x = row(lx, top + y, favs, fav, pad)[0];
                let c = [x, top + y, x + fav[1], top + y + fav[1]];
                ui.icon_button(id("fav_add"), c, Icon::Plus, Flags { selected: false, disabled: favs >= st.favorites as usize });
            }
            ui.claim(r);
            r
        })
    }

    /// 这一帧点了什么、拖了什么。调色板的展开和自选色的 HSV 在这里改（只属于小纸）。
    pub fn handle(&mut self, e: &Event, theme: &Theme, t: InkTool, sk: &Sketcher) -> Option<Pick> {
        let st = &theme.stroke;
        let lerp = |[lo, hi]: [f32; 2], v: f32| lo + (hi - lo) * v;
        match *e {
            Event::Clicked(i) if i == id("more") => {
                self.palette = !self.palette;
                self.hsv = current_hsv(theme, sk);
                None
            }
            Event::Clicked(i) if let Some(k) = (0..st.quick.len()).find(|k| i == id(&format!("quick:{k}"))) => Some(Pick::Color(quick_key(&st.quick[k]), true)),
            Event::Clicked(i) if i == id("fav_add") => Some(Pick::AddFavorite),
            Event::Clicked(i) => {
                if let Some(k) = (0..sk.pen.favorites.len()).find(|k| i == id(&format!("fav:{k}"))) {
                    return Some(Pick::Favorite(k));
                }
                if t == InkTool::Brush {
                    st.brushes.iter().find(|b| i == id(&format!("item:{b}"))).map(|b| Pick::Brush(b.clone()))
                } else {
                    st.decos.iter().find(|d| i == id(&format!("item:{d}"))).map(|d| Pick::Deco(d.clone()))
                }
            }
            Event::Context(i) => (0..sk.pen.favorites.len()).find(|k| i == id(&format!("fav:{k}"))).map(Pick::Unfavorite),
            Event::Picked(i, k) if i == id("palette") => {
                let grid = swatches(theme, sk);
                let key = grid.get(k).map(|(c, _)| c.clone()).or_else(|| sk.pen.recent.get(k - grid.len()).map(|c| Some(c.clone())))?;
                Some(Pick::Color(key, true))
            }
            Event::Slid(i, [v, w], done) => {
                if i == id("size") {
                    Some(Pick::Size(lerp(st.size_range, v), done))
                } else if i == id("alpha") {
                    Some(Pick::Alpha(lerp(st.alpha_range, v), done))
                } else if i == id("eraser") {
                    Some(Pick::Eraser(lerp(st.eraser_range, v), done))
                } else if i == id("palette").part("sv") {
                    (self.hsv[1], self.hsv[2]) = (v, 1.0 - w);
                    Some(Pick::Color(Some(rgb_hex(hsv_rgb(self.hsv))), done))
                } else if i == id("palette").part("hue") {
                    self.hsv[0] = v;
                    Some(Pick::Color(Some(rgb_hex(hsv_rgb(self.hsv))), done))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// 当前颜色的 HSV（自选那块从这里开始拖）。
fn current_hsv(theme: &Theme, sk: &Sketcher) -> [f32; 3] {
    let own = theme.brush.get(&sk.brush).map_or(theme.stroke.neutral, |b| b.color);
    let [r, g, b, _] = paint::ink(theme, sk.color.as_deref(), own).0;
    rgb_hsv([r, g, b])
}

/// 当前这支笔存成一支收藏。
pub fn favorite_of(theme: &Theme, sk: &Sketcher) -> Favorite {
    Favorite { brush: sk.brush.clone(), color: sk.color.clone(), size: sk.pen.size(&sk.brush, theme), alpha: sk.pen.alpha(&sk.brush, theme) }
}
