//! 字的规矩（restyle-v3.md 1.4）：字距按字号取档。汉字小字要松、大字要紧。
//! 在合样式时算进 `TextStyle.tracking`（Theme::resolve），不是每帧算；白板上的字按设计字号（缩放 1 时）取档。

use serde::Deserialize;

/// [type]：`tracking = [[字号上限, em], …]`，按上限从小到大排；超过最后一档取最后一档。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeRule {
    pub tracking: Vec<[f32; 2]>,
}

impl TypeRule {
    /// 这个字号该用的字距（em）。
    pub fn tracking(&self, size: f32) -> f32 {
        self.tracking.iter().find(|[max, _]| size <= *max).or(self.tracking.last()).map_or(0.0, |[_, em]| *em)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn four_steps() {
        let r = super::TypeRule { tracking: vec![[14.0, 0.06], [17.0, 0.08], [25.0, 0.04], [999.0, 0.0]] };
        assert_eq!([11.0, 14.0, 14.5, 17.0, 19.0, 26.0, 64.0].map(|s| r.tracking(s)), [0.06, 0.06, 0.08, 0.08, 0.04, 0.0, 0.0]);
    }
}
