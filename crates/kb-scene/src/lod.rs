//! 语义缩放的级别规则（design/visual.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。
//! 级别之间的过渡不在这里：级别一变，目标样式就变，kb-motion 负责把它过渡过去。
//! 白板上只有标签级和卡片级（点级退出白板，design/space.md 规则 3）：字看不清的卡画纸形（space.rs），不缩成点。

use kb_theme::{Lod, theme::LodRule};

const LEVELS: [Lod; 2] = [Lod::Label, Lod::Card];

pub fn level(zoom: f64, rule: &LodRule, prev: Lod) -> Lod {
    let prev = LEVELS.iter().position(|l| *l == prev).unwrap_or(0);
    LEVELS[step(zoom, &[rule.label_to_card], rule.hysteresis, prev)]
}

/// 一串从小到大的分界线，带回差：返回缩放在第几格。
pub fn step(zoom: f64, bounds: &[f64], hysteresis: f64, prev: usize) -> usize {
    // 每条分界线单独看：原来在线上方的，要低于 线-h 才下来；原来在下方的，要高于 线+h 才上去。
    bounds.iter().enumerate().filter(|&(i, &b)| if prev > i { zoom >= b - hysteresis } else { zoom >= b + hysteresis }).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: LodRule = LodRule { label_to_card: 0.6, hysteresis: 0.05, greek: [0.3, 0.4], tiny: 3.5, flat: 12.0, corner: 4.0 };

    #[test]
    fn two_levels_with_hysteresis() {
        assert_eq!(level(0.01, &RULE, Lod::Card), Lod::Label, "没有点级");
        assert_eq!(level(2.0, &RULE, Lod::Label), Lod::Card);
        assert_eq!(level(0.62, &RULE, Lod::Label), Lod::Label, "刚过阈值还不上去");
        assert_eq!(level(0.58, &RULE, Lod::Card), Lod::Card, "刚低于阈值还不下来");
    }
}
