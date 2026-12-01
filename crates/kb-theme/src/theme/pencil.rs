//! [pencil]：手绘笔触。

use serde::Deserialize;

/// 铅笔笔触（作用于边框和连线）。形状本身严格标准，手绘感只来自线条怎么画。
/// 偏移、抖动、出头都是屏幕像素；全部为 0（passes ≤ 1）就是干净的标准线。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pencil {
    /// 画几遍细线（1–3）。
    pub passes: f32,
    /// 每遍的固定错位，最大值。
    pub offset: f32,
    /// 后一遍的透明度是前一遍乘以 fade。
    pub fade: f32,
    /// 沿法线的细小抖动幅度。
    pub jitter: f32,
    /// 抖动的波长，单位跟形状自己的尺寸走（卡片是世界单位，点和标签是屏幕像素），缩放时纹路不变。
    pub jitter_wavelength: f32,
    /// 线宽沿路径平滑变化的比例（0.15 = ±15%）。
    pub width_var: f32,
    pub width_wavelength: f32,
    /// 直线在尖角处出头多少。
    pub overshoot: f32,
    /// 沿线取样的间距。
    pub step: f32,
    /// 起笔、收笔变细的比例：0 不收，1 收到尖。闭合形状和虚线的每一段也是"一笔"。
    #[serde(default)]
    pub taper: f32,
    /// 颗粒：线条透明度乘一张平铺的噪声，0 没有，1 最淡处透明。
    pub grain: f32,
    /// 马克笔一笔落在一行字的哪里：[从行高的几成起, 占行高几成]，聊天粗体下的宽带。
    #[serde(default)]
    pub marker: [f32; 2],
    /// [pencil.brush]："画的线"（插画、清单的方框和勾、想法卡标题下那一笔）的笔压。上面那组是几何线
    /// （纸边、框、控件），干净；两类线分开，框才不会跟着抖（visual-language.md「线」）。
    #[serde(default)]
    pub brush: Brushwork,
}

/// 画的线的笔压：粗细起伏、首尾收细、一点点抖动。几何线那组的其余字段（step、grain）照用。
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brushwork {
    pub jitter: f32,
    pub jitter_wavelength: f32,
    pub width_var: f32,
    pub width_wavelength: f32,
    pub overshoot: f32,
    pub taper: f32,
}

impl Pencil {
    /// 画的线用的笔：几何线这支笔换上 [pencil.brush] 的笔压。
    pub fn drawn(&self) -> Pencil {
        let b = self.brush;
        Pencil { jitter: b.jitter, jitter_wavelength: b.jitter_wavelength, width_var: b.width_var, width_wavelength: b.width_wavelength, overshoot: b.overshoot, taper: b.taper, passes: 1.0, ..*self }
    }

    pub fn is_clean(&self) -> bool {
        self.passes <= 1.0 && self.jitter == 0.0 && self.width_var == 0.0 && self.overshoot == 0.0 && self.taper == 0.0
    }
}
