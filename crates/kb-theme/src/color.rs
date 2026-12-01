//! 颜色的写法（restyle-v3.md 1.1、1.6）：
//! - "#rrggbb" / "#rrggbbaa"；
//! - "oklch(l c h)" 或 "oklch(l c h / a)"，l 可以写百分数；超出 sRGB 的按 CSS 压彩度（oklab.rs）；
//! - "mix(a, b, t)"：在 oklab 里把 a 往 b 走 t（带透明度时按 CSS color-mix 预乘），a、b 可以是上面任一种，也可以再套 mix。
//!   主题里的 "$名字" 在加载时已换成文字（load.rs），所以这里只见颜色本身。都在加载时算成一个颜色，画的人只拿结果，
//!   所以不算"kb-motion 以外的插值"。
//! - "@名字"：当前节点那一家区域色里的一员（`@solid` `@soft` `@line` `@tray` …，配方在 [region]，region.rs）。

use serde::{Deserialize, Deserializer, de::Error};

use crate::oklab;

/// sRGB 0–1，带透明度。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba(pub [f32; 4]);

impl Rgba {
    /// 底色够亮：上面的字配深色（书脊、封面挑 *_dark / *_light 部件）。亮度按 Rec.709 系数。
    pub fn is_light(self) -> bool {
        0.2126 * self.0[0] + 0.7152 * self.0[1] + 0.0722 * self.0[2] > 0.55
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if let Some(hex) = s.strip_prefix('#') {
            return hex_color(hex);
        }
        if let Some(body) = s.strip_prefix("oklch(").and_then(|b| b.strip_suffix(')')) {
            return oklch(body);
        }
        let body = s.strip_prefix("mix(").and_then(|b| b.strip_suffix(')'))?;
        let [a, b, t] = split_args(body)?;
        Some(Self::parse(a)?.mix(Self::parse(b)?, t.trim().parse().ok()?))
    }

    /// 在 oklab 里从自己往 to 走 t（0 = 自己，1 = to）。透明度按 CSS color-mix 预乘：
    /// 往透明里淡只降透明度、色相不变。区域色推导（region.rs）和 `mix()` 写法共用这一个函数。
    pub fn mix(self, to: Rgba, t: f32) -> Rgba {
        let t = t as f64;
        let (a0, a1) = (self.0[3] as f64, to.0[3] as f64);
        let alpha = a0 + (a1 - a0) * t;
        if alpha <= 0.0 {
            return self.with_alpha(0.0);
        }
        let (p, q) = (oklab::from_srgb([self.0[0], self.0[1], self.0[2]]), oklab::from_srgb([to.0[0], to.0[1], to.0[2]]));
        let lab = [0, 1, 2].map(|i| (p[i] * a0 + (q[i] * a1 - p[i] * a0) * t) / alpha);
        let [r, g, b] = oklab::to_srgb(lab);
        Rgba([r, g, b, alpha as f32])
    }

    /// 透明度乘 o（过渡、淡出）。画图元的颜色都走它。
    pub fn alpha(self, o: f32) -> [f32; 4] {
        let [r, g, b, a] = self.0;
        [r, g, b, a * o]
    }

    /// 同 `alpha`，换成 8 位（排版里一段字另用的颜色是 8 位，见 kb-text Span::color）。
    pub fn alpha8(self, o: f32) -> [u8; 4] {
        self.alpha(o).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// 同一个颜色换透明度（区域色配方 `alpha`）。
    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba([self.0[0], self.0[1], self.0[2], a])
    }
}

fn hex_color(hex: &str) -> Option<Rgba> {
    if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|b| b as f32 / 255.0);
    let a = if hex.len() == 8 { byte(6)? } else { 1.0 };
    Some(Rgba([byte(0)?, byte(2)?, byte(4)?, a]))
}

/// "l c h" 或 "l c h / a"；l 写百分数时除以 100。
fn oklch(body: &str) -> Option<Rgba> {
    let (lch, alpha) = match body.split_once('/') {
        Some((lch, a)) => (lch, a.trim().parse::<f32>().ok()?),
        None => (body, 1.0),
    };
    let num = |v: &str| -> Option<f64> { v.strip_suffix('%').map_or_else(|| v.parse().ok(), |p| p.parse::<f64>().ok().map(|x| x / 100.0)) };
    let mut it = lch.split_whitespace();
    let (l, c, h) = (num(it.next()?)?, it.next()?.parse::<f64>().ok()?, it.next()?.parse::<f64>().ok()?);
    if it.next().is_some() {
        return None;
    }
    let [r, g, b] = oklab::to_srgb(oklab::from_lch([l, c, h]));
    Some(Rgba([r, g, b, alpha]))
}

/// 按顶层逗号分成三段（括号里的逗号不算：参数本身可以是 oklch(…) 或 mix(…)）。
fn split_args(body: &str) -> Option<[&str; 3]> {
    let (mut depth, mut cuts) = (0i32, Vec::new());
    for (i, ch) in body.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => cuts.push(i),
            _ => {}
        }
    }
    let [i, j] = cuts[..] else { return None };
    Some([&body[..i], &body[i + 1..j], &body[j + 1..]])
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| D::Error::custom(format!("颜色写法不对: {s}")))
    }
}

/// 一家区域色里的哪一员（[region] 的配方名，或 `solid`）。名字驻留成 'static，样式能复制。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot(pub &'static str);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorRef {
    Rgba(Rgba),
    Slot(Slot),
}

impl<'de> Deserialize<'de> for ColorRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        match s.strip_prefix('@') {
            Some(name) => Ok(Self::Slot(Slot(crate::style::intern(name)))),
            None => Rgba::parse(&s).map(Self::Rgba).ok_or_else(|| D::Error::custom(format!("颜色写法不对: {s}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn close(c: Rgba, want: [f32; 4], tol: f32) {
        assert!(c.0.iter().zip(want).all(|(a, b)| (a - b).abs() <= tol), "{:?} ≠ {want:?}", c.0);
    }

    #[test]
    fn oklch_matches_css_reference() {
        // CSS Color 4 的例子：sRGB 红、绿（#008000）、白
        close(Rgba::parse("oklch(62.8% 0.2577 29.23)").unwrap(), [1.0, 0.0, 0.0, 1.0], 0.01);
        close(Rgba::parse("oklch(0.5198 0.1769 142.5)").unwrap(), [0.0, 128.0 / 255.0, 0.0, 1.0], 0.01);
        close(Rgba::parse("oklch(1 0 0 / 0.5)").unwrap(), [1.0, 1.0, 1.0, 0.5], 0.001);
        // 往返：同色相混还是自己；桌面 #E6E8EB 是偏蓝的冷灰（b < 0）
        let c = Rgba::parse("#E6E8EB").unwrap();
        close(Rgba::parse("mix(#E6E8EB, #E6E8EB, 0.3)").unwrap(), c.0, 0.002);
        let [l, a, b] = oklab::from_srgb([c.0[0], c.0[1], c.0[2]]);
        assert!(l > 0.9 && a.abs() < 0.01 && b < 0.0);
    }

    #[test]
    fn out_of_gamut_keeps_lightness_and_hue() {
        // 黄的深一档（区域色 line 配方）超出 sRGB：压彩度后仍在 0–1，明度、色相基本不动（CSS 最后一步裁剪允许一个 JND，色相会偏几度）
        let c = Rgba::parse("oklch(0.55 0.15 88)").unwrap();
        assert!(c.0[..3].iter().all(|v| (0.0..=1.0).contains(v)));
        let [l, _, h] = oklab::to_lch(oklab::from_srgb([c.0[0], c.0[1], c.0[2]]));
        assert!((l - 0.55).abs() < 0.02 && (h - 88.0).abs() < 6.0, "l {l} h {h}");
    }

    #[test]
    fn mix_in_oklab() {
        // 黑白各半：oklab L = 0.5 → sRGB 约 #636363
        close(Rgba::parse("mix(#000000, #FFFFFF, 0.5)").unwrap(), [99.0 / 255.0, 99.0 / 255.0, 99.0 / 255.0, 1.0], 0.005);
        // 往透明里淡：颜色不变，只降透明度（样张 --hover = 纸色 55%）
        close(Rgba::parse("mix(#FBFCFD, #28282800, 0.45)").unwrap(), [0xFB as f32 / 255.0, 0xFC as f32 / 255.0, 0xFD as f32 / 255.0, 0.55], 0.003);
        // 套娃和 oklch 参数
        assert!(Rgba::parse("mix(oklch(0.76 0.13 35), mix(#FFF000, #000000, 0.5), 0.6)").is_some());
        assert!(Rgba::parse("mix(#000000, #FFFFFF)").is_none());
    }
}
