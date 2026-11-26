//! 线描小图标（主题 [doodle.<名>]）：24 网格的 SVG 路径，分五层——
//! ink 描墨线（走 [pencil] 的那支笔）、paper 形状里的白纸、solid 实心墨块、knock 实心墨上挖出的白、tint 填所在卡片 @mid 的色块。
//! 路径只在主题加载时解析、压平成折线一次（kurbo），画的时候不再碰字符串。和 lab/archive/old-canvas/sketch/draw.js 的 doodle 对应。

use kurbo::{BezPath, PathEl};
use serde::Deserialize;

/// 一条子路径压平后的折线（24 网格坐标）。
#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    pub pts: Vec<[f32; 2]>,
    pub closed: bool,
}

/// 路径坐标所在网格的边长：图标画在边长 size 的方框里时，一格是 size / GRID。
pub const GRID: f32 = 24.0;

/// 主题里全部小图标，按名字查。
pub type Doodles = std::collections::HashMap<String, Doodle>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doodle {
    pub ink: Vec<Sub>,
    pub paper: Vec<Sub>,
    pub solid: Vec<Sub>,
    pub knock: Vec<Sub>,
    pub tint: Vec<Sub>,
}

/// 主题文件里的写法：每层一个字符串数组。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    ink: Vec<String>,
    #[serde(default)]
    paper: Vec<String>,
    #[serde(default)]
    solid: Vec<String>,
    #[serde(default)]
    knock: Vec<String>,
    #[serde(default)]
    tint: Vec<String>,
}

/// 压平的精度（24 网格单位）：放大到 100 像素也看不出折线。
const FLATNESS: f64 = 0.02;

fn parse(layer: &[String]) -> Result<Vec<Sub>, String> {
    let mut out = Vec::new();
    for d in layer {
        let path = BezPath::from_svg(d).map_err(|e| format!("图标路径写法不对 {d}: {e}"))?;
        let mut cur: Option<Sub> = None;
        kurbo::flatten(path.elements().iter().copied(), FLATNESS, |el| match el {
            PathEl::MoveTo(p) => {
                out.extend(cur.take());
                cur = Some(Sub { pts: vec![[p.x as f32, p.y as f32]], closed: false });
            }
            PathEl::LineTo(p) => {
                if let Some(c) = &mut cur {
                    c.pts.push([p.x as f32, p.y as f32]);
                }
            }
            PathEl::ClosePath => {
                if let Some(c) = &mut cur {
                    c.closed = true;
                }
            }
            _ => {}
        });
        out.extend(cur);
    }
    // 闭合形状末点和起点重合时去掉重复点（轮廓自己会接回起点）。
    for s in &mut out {
        if s.closed && s.pts.len() > 2 && s.pts.first() == s.pts.last() {
            s.pts.pop();
        }
    }
    Ok(out)
}

impl<'de> Deserialize<'de> for Doodle {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = Raw::deserialize(d)?;
        let layer = |v: &[String]| parse(v).map_err(serde::de::Error::custom);
        Ok(Doodle { ink: layer(&raw.ink)?, paper: layer(&raw.paper)?, solid: layer(&raw.solid)?, knock: layer(&raw.knock)?, tint: layer(&raw.tint)? })
    }
}
