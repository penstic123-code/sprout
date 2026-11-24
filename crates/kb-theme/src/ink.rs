//! [stroke]：手绘笔迹的样子和采样参数（design/visual.md「手绘」）。笔迹的粗细是世界单位，跟着白板缩放（矢量）；
//! 采样间距、拟合容差、橡皮擦和套索是屏幕像素，手感不随缩放变。

use serde::Deserialize;

use crate::Rgba;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strokes {
    /// 相邻两个采样点至少隔多远（屏幕像素）。
    pub sample: f32,
    /// 平滑：每个点和前后各几个点取平均。
    pub smooth: f32,
    /// 曲线拟合的容差（屏幕像素）：偏离不到这么多的点去掉，画的时候再按曲线连回去。
    pub tolerance: f32,
    /// 首尾离多近算"圈"（占笔迹外接框对角线的比例）：圈住卡片的笔迹记成语义笔迹。
    pub close: f32,
    pub pen: Ink,
    pub highlighter: Ink,
    /// 橡皮擦：width 是擦到的半径（屏幕像素），color 是擦过的笔迹淡成的颜色倍数（只用透明度）。
    pub eraser: Ink,
    /// 套索：拖动中的虚线（屏幕像素）。
    pub lasso: Ink,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ink {
    pub color: Rgba,
    pub width: f32,
    /// 整条笔迹的透明度（荧光笔半透明，叠在一起不加深）。
    #[serde(default = "one")]
    pub alpha: f32,
    /// 压感对粗细的影响 0–1：0 = 一样粗，1 = 压力 0 时细到没有。
    #[serde(default)]
    pub pressure: f32,
    /// 虚线 [实, 空]；不写是实线。
    #[serde(default)]
    pub dash: [f32; 2],
}

fn one() -> f32 {
    1.0
}

impl Strokes {
    /// 按工具名（kb-domain Tool::key）取样子。
    pub fn ink(&self, tool: &str) -> &Ink {
        match tool {
            "highlighter" => &self.highlighter,
            _ => &self.pen,
        }
    }
}
