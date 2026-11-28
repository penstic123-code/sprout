//! 图元 → vello 场景，一种图元一段。

use kb_scene::draw::{Paint, Point, Prim, Rect, corner_path};
use vello::{
    Scene,
    kurbo::{self, Affine, BezPath, Cap, Join, RoundedRect, Stroke},
    peniko::{self, Color, Fill, Gradient},
};

use crate::{images::Images, text::TextCache, tiles::Tiles};

/// 每帧复用的临时路径缓冲，避免每个圆角/虚线/折线图元都在界面线程上分配新 Vec。
#[derive(Default)]
pub struct Scratch {
    path: BezPath,
    ring: Vec<Point>,
}

/// turns 是 Turn/Unturn、Layer/Unlayer 叠起来的变换栈（空 = 不变换）；每个图元按栈顶的变换画，图元本身不改。
/// images 是 None（没接知识库的渲染器：基准、控件图库）时不画位图。
pub fn prim(scene: &mut Scene, text: &mut TextCache, tiles: &mut Tiles, images: Option<&mut Images>, turns: &mut Vec<Affine>, scratch: &mut Scratch, p: &Prim) {
    let id = turns.last().copied().unwrap_or(Affine::IDENTITY);
    match p {
        Prim::Fill { rect, radius, corner, color } => match sharp(rect, *radius) {
            Some(r) => scene.fill(Fill::NonZero, id, Color::new(*color), None, &r),
            None if *corner > 1.0 => {
                smooth(&mut scratch.path, rect, *radius, *corner);
                scene.fill(Fill::NonZero, id, Color::new(*color), None, &scratch.path)
            }
            None => scene.fill(Fill::NonZero, id, Color::new(*color), None, &rounded(rect, *radius)),
        },
        Prim::Stroke { rect, radius, corner, color, width, dash } => {
            let stroke = Stroke::new(*width as f64);
            // 周期不到 DASH_MIN 像素的虚线（远看）分辨不出一段段，按实线画。
            if dash[0] + dash[1] >= DASH_MIN {
                dashed(scratch, rect, *radius, *dash);
                scene.stroke(&stroke, id, Color::new(*color), None, &scratch.path)
            } else if let Some(r) = sharp(rect, *radius) {
                scene.stroke(&stroke, id, Color::new(*color), None, &r)
            } else if *corner > 1.0 {
                smooth(&mut scratch.path, rect, *radius, *corner);
                scene.stroke(&stroke, id, Color::new(*color), None, &scratch.path)
            } else {
                scene.stroke(&stroke, id, Color::new(*color), None, &rounded(rect, *radius))
            }
        }
        Prim::Line { points, color, width } => {
            let stroke = Stroke::new(*width as f64).with_caps(Cap::Round).with_join(Join::Round);
            fill_path(&mut scratch.path, std::slice::from_ref(points), false);
            scene.stroke(&stroke, id, Color::new(*color), None, &scratch.path);
        }
        Prim::Poly { rings, color } => {
            fill_path(&mut scratch.path, rings, true);
            scene.fill(Fill::NonZero, id, Color::new(*color), None, &scratch.path)
        }
        Prim::Area { rings, paint } => {
            fill_path(&mut scratch.path, rings, true);
            match paint {
                Paint::Solid(c) => scene.fill(Fill::NonZero, id, Color::new(*c), None, &scratch.path),
                Paint::Radial { center, radius, stops } => {
                    let g = Gradient::new_radial((center[0] as f64, center[1] as f64), *radius)
                        .with_stops(stops.map(|(t, c)| (t, Color::new(c))));
                    scene.fill(Fill::NonZero, id, &g, None, &scratch.path)
                }
                Paint::Linear { from, to, stops } => {
                    let g = Gradient::new_linear((from[0] as f64, from[1] as f64), (to[0] as f64, to[1] as f64))
                        .with_stops(stops.map(|(t, c)| (t, Color::new(c))));
                    scene.fill(Fill::NonZero, id, &g, None, &scratch.path)
                }
                Paint::Tile { tile, color, anchor, scale } => {
                    let brush = Affine::translate((anchor[0] as f64, anchor[1] as f64)) * Affine::scale(*scale as f64);
                    scene.fill(Fill::NonZero, id, &tiles.get(*tile, *color).clone().with_alpha(color[3]), Some(brush), &scratch.path)
                }
            }
        }
        Prim::Shadow { rect, radius, blur, color } => {
            // 主题里的 blur 按 CSS 的习惯是模糊半径，高斯的标准差取它的一半。
            let r = kurbo::Rect::new(rect[0] as f64, rect[1] as f64, rect[2] as f64, rect[3] as f64);
            scene.draw_blurred_rounded_rect(id, r, Color::new(*color), *radius as f64, *blur as f64 / 2.0)
        }
        Prim::Text(t) => text.draw(scene, t, id),
        Prim::Image { rect, src, alpha } => {
            let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
            let Some(brush) = images.and_then(|i| i.get(src, [w, h])) else { return };
            let (iw, ih) = (brush.image.width as f32, brush.image.height as f32);
            // 铺满 rect，多出的裁掉（居中裁）。
            let k = (w / iw).max(h / ih);
            let (x, y) = (rect[0] + (w - iw * k) / 2.0, rect[1] + (h - ih * k) / 2.0);
            let shape = kurbo::Rect::new(rect[0] as f64, rect[1] as f64, rect[2] as f64, rect[3] as f64);
            let at = Affine::translate((x as f64, y as f64)) * Affine::scale(k as f64);
            scene.fill(Fill::NonZero, id, &brush.with_alpha(*alpha), Some(at), &shape)
        }
        Prim::Clip { rect, radius, corner } => match sharp(rect, *radius) {
            Some(r) => scene.push_clip_layer(Fill::NonZero, id, &r),
            None if *corner > 1.0 => {
                smooth(&mut scratch.path, rect, *radius, *corner);
                scene.push_clip_layer(Fill::NonZero, id, &scratch.path)
            }
            None => scene.push_clip_layer(Fill::NonZero, id, &rounded(rect, *radius)),
        },
        Prim::Unclip => scene.pop_layer(),
        Prim::Turn { center, angle } => turns.push(id * Affine::rotate_about(*angle as f64, kurbo::Point::new(center[0] as f64, center[1] as f64))),
        Prim::Unturn => {
            turns.pop();
        }
        // 透明度层：vello 的 push_layer 把之后画的整组乘 alpha、裁到 clip（clip 和组里的图元用同一个变换）。
        Prim::Layer { clip, alpha, transform } => {
            let t = id * Affine::new(transform.map(f64::from));
            let shape = kurbo::Rect::new(clip[0] as f64, clip[1] as f64, clip[2] as f64, clip[3] as f64);
            scene.push_layer(Fill::NonZero, peniko::Mix::Normal, *alpha, t, &shape);
            turns.push(t);
        }
        Prim::Unlayer => {
            scene.pop_layer();
            turns.pop();
        }
    }
}

/// 连在一起、同一种不透明色、直角、不变换的填充并成一条路径，编码一次（远看平铺几千张平涂的卡，restyle-v3.md 2.10）。
/// 不透明的同色矩形合起来画（非零环绕，重叠处只涂一次）和一个个画像素上一样；vello 每个绘制对象有固定的编码开销，
/// 几千个几像素的矩形时比路径本身还贵（量过：每个约 0.45 µs）。半透明的不并：重叠处叠两遍和一遍颜色不同。
#[derive(Default)]
pub struct Batch {
    path: BezPath,
    color: Option<[f32; 4]>,
}

impl Batch {
    /// p 能并进来就并、返回 true；不能并的，先把手上并好的画掉、返回 false（调用方照常编码 p，先后不变）。
    pub fn add(&mut self, scene: &mut Scene, turned: bool, p: &Prim) -> bool {
        match p {
            Prim::Fill { rect, radius, color, .. } if !turned && color[3] >= 1.0 && *radius < SHARP_BELOW => {
                if self.color != Some(*color) {
                    self.flush(scene);
                    self.color = Some(*color);
                }
                let [x0, y0, x1, y1] = rect.map(f64::from);
                self.path.move_to((x0, y0));
                self.path.line_to((x1, y0));
                self.path.line_to((x1, y1));
                self.path.line_to((x0, y1));
                self.path.close_path();
                true
            }
            _ => {
                self.flush(scene);
                false
            }
        }
    }

    /// 把并好的画掉（一帧结束、或遇到不能并的图元时）。
    pub fn flush(&mut self, scene: &mut Scene) {
        if let Some(c) = self.color.take() {
            scene.fill(Fill::NonZero, Affine::IDENTITY, Color::new(c), None, &self.path);
            self.path.truncate(0);
        }
    }
}

/// 虚线一个周期至少这么多屏幕像素才切段；再短就是一条实线（远看分辨不出，也免得一圈切出成千上万段）。
const DASH_MIN: f32 = 2.0;

/// 圆角半径不到这么多屏幕像素就按直角矩形编码：差别落不满一个像素的角，看不出；
/// kurbo 的圆角矩形每个角都按弧线现算三次曲线，远看一屏几千张纸（纸叠、微缩里的小卡圆角都只剩零点几像素）时是编码里最贵的一项。
const SHARP_BELOW: f32 = 0.5;

fn sharp(r: &Rect, radius: f32) -> Option<kurbo::Rect> {
    (radius < SHARP_BELOW).then(|| kurbo::Rect::new(r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64))
}

fn rounded(r: &Rect, radius: f32) -> RoundedRect {
    RoundedRect::new(r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64, radius as f64)
}

/// 连续曲率角的圆角矩形（restyle-v3.md 2.10）：四段三次贝塞尔 + 四条直边，形状只在 kb-scene draw::corner_path 算一处。
fn smooth(b: &mut BezPath, r: &Rect, radius: f32, k: f32) {
    let pt = |p: &Point| (p[0] as f64, p[1] as f64);
    b.truncate(0);
    for (i, [p0, c1, c2, p3]) in corner_path(*r, radius, k).iter().enumerate() {
        if i == 0 {
            b.move_to(pt(p0));
        } else {
            b.line_to(pt(p0));
        }
        b.curve_to(pt(c1), pt(c2), pt(p3));
    }
    b.close_path();
}

/// 虚线圆角矩形：沿边走一圈（直边两点、圆角几段折线），按 [实, 空] 切成一段段，放进同一条路径描一次。
/// 不用 kurbo 的 `with_dashes`：它对每条描边先展平再切，一屏几百张草稿纸叠的虚线纸边要十毫秒级。
/// 第 k 段实线占全长上的 [k·周期, k·周期 + 实]，每条边只和落在它上面的几段求交（不累加步长，浮点误差不会卡住）。
fn dashed(s: &mut Scratch, r: &Rect, radius: f32, [on, off]: [f32; 2]) {
    let period = f64::from(on + off);
    outline(&mut s.ring, r, radius);
    s.path.truncate(0);
    // s0：这条边起点走过的长度；last：上一段实线画到的那一点（接着画就不另起一笔）。
    let (mut s0, mut last) = (0.0f64, None);
    for w in s.ring.windows(2) {
        let (a, c) = (w[0].map(f64::from), w[1].map(f64::from));
        let len = (c[0] - a[0]).hypot(c[1] - a[1]);
        if len <= 0.0 {
            continue;
        }
        let at = |t: f64| {
            let u = (t - s0) / len;
            (a[0] + (c[0] - a[0]) * u, a[1] + (c[1] - a[1]) * u)
        };
        let s1 = s0 + len;
        for k in (s0 / period).floor() as i64..=(s1 / period).floor() as i64 {
            let (d0, d1) = ((k as f64 * period).max(s0), (k as f64 * period + f64::from(on)).min(s1));
            if d0 >= d1 {
                continue;
            }
            if last != Some(d0) {
                s.path.move_to(at(d0));
            }
            s.path.line_to(at(d1));
            last = Some(d1);
        }
        s0 = s1;
    }
}

/// 圆角矩形的一圈折线（闭合，首尾同一点）：每个圆角按半径分几段（半径的屏幕像素一半，2 到 12 段）。
fn outline(pts: &mut Vec<Point>, r: &Rect, radius: f32) {
    let rad = radius.min((r[2] - r[0]) / 2.0).min((r[3] - r[1]) / 2.0).max(0.0);
    let n = ((rad / 2.0).ceil() as usize).clamp(2, 12);
    // 四个圆角的圆心和起始角（顺时针：右上、右下、左下、左上）。
    let corners = [([r[2] - rad, r[1] + rad], -90.0f32), ([r[2] - rad, r[3] - rad], 0.0), ([r[0] + rad, r[3] - rad], 90.0), ([r[0] + rad, r[1] + rad], 180.0)];
    pts.clear();
    pts.push([r[0] + rad, r[1]]);
    for (c, start) in corners {
        for i in 0..=n {
            let a = (start + 90.0 * i as f32 / n as f32).to_radians();
            pts.push([c[0] + rad * a.cos(), c[1] + rad * a.sin()]);
        }
    }
    let first = pts[0];
    pts.push(first);
}

fn fill_path(b: &mut BezPath, rings: &[Vec<Point>], close: bool) {
    b.truncate(0);
    for ring in rings {
        let mut pts = ring.iter().map(|p| (p[0] as f64, p[1] as f64));
        let Some(first) = pts.next() else { continue };
        b.move_to(first);
        pts.for_each(|p| b.line_to(p));
        if close {
            b.close_path();
        }
    }
}
