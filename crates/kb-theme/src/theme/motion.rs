//! [motion]：弹簧、过渡和缓动。

use std::collections::HashMap;
use serde::Deserialize;
use super::*;

/// [motion]：按时长走的过渡（[motion] 下直接写名字）和 [motion.spring.<名>] 的弹簧。
#[derive(Clone, Debug, Deserialize)]
pub struct MotionSet {
    pub spring: HashMap<String, Spring>,
    #[serde(flatten)]
    pub transitions: HashMap<String, Transition>,
}

/// [motion.spring.<名>]：带速度的弹簧（kb-motion spring.rs）。几组：open、zoom、play，外加退路 default。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    /// 劲度：越大越快到。
    pub stiffness: f32,
    /// 阻尼比：小于 1 会轻轻回弹，1 刚好不回弹。
    pub damping: f32,
    /// 离终点这么近且速度小于它的 10 倍就算到了（和这根弹簧的量同单位）。
    pub rest: f32,
}

impl Theme {
    /// 弹簧参数；写错或缺的名字退回 [motion.spring.default]（和 `transition` 同一个规矩），不 panic。
    pub fn spring(&self, name: &str) -> Spring {
        self.motion.spring.get(name).or_else(|| self.motion.spring.get("default")).copied().expect("[motion.spring.default] 必须有")
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub ms: f32,
    pub ease: Ease,
}

impl Transition {
    /// 时长换成秒（界面时钟是秒；只当等待时长用的项，比如悬停签的 tag_delay，就读这个）。
    pub fn secs(&self) -> f64 {
        f64::from(self.ms) / 1000.0
    }
}

/// 缓动。主题里写名字：内置的几条旧曲线，或 [ease] 里的一条三次贝塞尔（加载时已换成控制点，load.rs）。
/// 解曲线在 kb-motion ease.rs。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    OutQuad,
    OutCubic,
    InOutCubic,
    /// CSS cubic-bezier(x1, y1, x2, y2)。
    Bezier([f32; 4]),
}

impl<'de> Deserialize<'de> for Ease {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Points([f32; 4]),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Points(p) => Ease::Bezier(p),
            Raw::Name(n) => match n.as_str() {
                "linear" => Ease::Linear,
                "out_quad" => Ease::OutQuad,
                "out_cubic" => Ease::OutCubic,
                "in_out_cubic" => Ease::InOutCubic,
                _ => return Err(serde::de::Error::custom(format!("没有这条缓动: {n}（[ease] 里也没有）"))),
            },
        })
    }
}
