//! 区域色：一个色源，一个推导函数（restyle-v3.md 1.6、ui-redesign.md「材质系统」）。
//! 主题只写七个源色（[palette.<名>] src，OKLCH）和一份配方（[region]）；加载时给每个色板算好一家，
//! 颜色写 "@soft" "@line" … 就取当前区域那一家。加一种用法 = 加一行配方，不改代码。

use serde::Deserialize;

use crate::{Rgba, oklab};

/// 一步配方：从源色出发，先换明度 / 彩度（l、c，色相不动），再往 into 走 t（oklab，同 `mix()`），最后换透明度。
/// 不写的项不动。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub l: Option<f32>,
    pub c: Option<f32>,
    pub into: Option<Rgba>,
    #[serde(default)]
    pub t: f32,
    pub alpha: Option<f32>,
}

/// 一家：`solid` 是源色本身，其余每个配方名一员。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Family {
    members: Vec<(&'static str, Rgba)>,
}

impl Family {
    pub fn get(&self, name: &str) -> Option<Rgba> {
        self.members.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
    }
}

impl Recipe {
    /// 这一步配方作用在 src 上。区域色的一家和画笔调色板的明度档（[stroke] shades）都走它。
    pub fn apply(&self, src: Rgba) -> Rgba {
        let mut c = src;
        if self.l.is_some() || self.c.is_some() {
            let [l, ch, h] = oklab::to_lch(oklab::from_srgb([c.0[0], c.0[1], c.0[2]]));
            let [red, g, b] = oklab::to_srgb(oklab::from_lch([self.l.map_or(l, f64::from), self.c.map_or(ch, f64::from), h]));
            c = Rgba([red, g, b, c.0[3]]);
        }
        if let Some(into) = self.into {
            c = c.mix(into, self.t);
        }
        self.alpha.map_or(c, |a| c.with_alpha(a))
    }
}

/// 唯一的推导函数：源色 + 配方 → 一家。
pub fn derive(src: Rgba, recipes: &[(String, Recipe)]) -> Family {
    let members = std::iter::once(("solid", src)).chain(recipes.iter().map(|(n, r)| (crate::style::intern(n), r.apply(src)))).collect();
    Family { members }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipes() -> Vec<(String, Recipe)> {
        let text = r##"
            soft = { into = "#FBFCFD", t = 0.84 }
            line = { l = 0.55 }
            tray = { l = 0.90, c = 0.012 }
            mark = { alpha = 0.35 }
        "##;
        text.parse::<toml::Table>().unwrap().into_iter().map(|(k, v)| (k, v.try_into().unwrap())).collect()
    }

    fn lch(c: Rgba) -> [f64; 3] {
        oklab::to_lch(oklab::from_srgb([c.0[0], c.0[1], c.0[2]]))
    }

    #[test]
    fn family_matches_material_css() {
        // material.css：--rv-soft = color-mix(in oklab, rv 16%, face)；--rv-line = oklch(from rv .55 c h)；
        // --rv-tray = oklch(from rv .9 .012 h)；卡标题荧光笔 = 实色 35%。
        let r = recipes();
        for src in ["oklch(0.76 0.13 35)", "oklch(0.86 0.15 88)", "oklch(0.86 0.16 122)", "oklch(0.76 0.14 150)", "oklch(0.76 0.11 180)", "oklch(0.76 0.11 235)", "oklch(0.72 0.13 295)"] {
            let s = Rgba::parse(src).unwrap();
            let f = derive(s, &r);
            assert_eq!(f.get("solid"), Some(s));
            assert_eq!(f.get("soft"), Rgba::parse(&format!("mix({src}, #FBFCFD, 0.84)")));
            let [l, _, h] = lch(f.get("line").unwrap());
            assert!((l - 0.55).abs() < 0.02 && (h - lch(s)[2]).abs() < 6.0, "{src} line l {l} h {h}");
            let [l, c, h] = lch(f.get("tray").unwrap());
            assert!((l - 0.90).abs() < 0.005 && (c - 0.012).abs() < 0.003 && (h - lch(s)[2]).abs() < 6.0, "{src} tray {l} {c} {h}");
            assert_eq!(f.get("mark"), Some(s.with_alpha(0.35)));
            assert_eq!(f.get("nope"), None);
        }
    }
}
