//! 颜色：主题里写 "#rrggbb" 或 "#rrggbbaa"；"@bg" / "@line" / "@mid" 指当前节点色板里的一格。

use serde::{Deserialize, Deserializer, de::Error};

/// sRGB 0–1，带透明度。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba(pub [f32; 4]);

impl Rgba {
    pub fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#')?;
        if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|b| b as f32 / 255.0);
        let a = if hex.len() == 8 { byte(6)? } else { 1.0 };
        Some(Self([byte(0)?, byte(2)?, byte(4)?, a]))
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| D::Error::custom(format!("颜色写法不对: {s}")))
    }
}

/// 色板里的三格（plan.md 8.4：浅底 / 线色 / 中间色）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Bg,
    Line,
    Mid,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorRef {
    Rgba(Rgba),
    Slot(Slot),
}

impl<'de> Deserialize<'de> for ColorRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let slot = match s.as_str() {
            "@bg" => Some(Slot::Bg),
            "@line" => Some(Slot::Line),
            "@mid" => Some(Slot::Mid),
            _ => None,
        };
        match slot {
            Some(slot) => Ok(Self::Slot(slot)),
            None => Rgba::parse(&s).map(Self::Rgba).ok_or_else(|| D::Error::custom(format!("颜色写法不对: {s}"))),
        }
    }
}
