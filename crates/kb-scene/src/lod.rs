//! 语义缩放的级别规则（design/visual.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。
//! 级别之间的过渡不在这里：级别一变，目标样式就变，kb-motion 负责把它过渡过去。

use kb_theme::{Lod, theme::LodRule};

const LEVELS: [Lod; 3] = [Lod::Dot, Lod::Label, Lod::Card];

pub fn level(zoom: f64, rule: &LodRule, prev: Lod) -> Lod {
    let prev = LEVELS.iter().position(|l| *l == prev).unwrap_or(0);
    LEVELS[step(zoom, &[rule.dot_to_label, rule.label_to_card], rule.hysteresis, prev)]
}

/// 一串从小到大的分界线，带回差：返回缩放在第几格。地图换层（map.rs）用同一条规则。
pub fn step(zoom: f64, bounds: &[f64], hysteresis: f64, prev: usize) -> usize {
    // 每条分界线单独看：原来在线上方的，要低于 线-h 才下来；原来在下方的，要高于 线+h 才上去。
    bounds.iter().enumerate().filter(|&(i, &b)| if prev > i { zoom >= b - hysteresis } else { zoom >= b + hysteresis }).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: LodRule = LodRule { dot_to_label: 0.3, label_to_card: 0.6, hysteresis: 0.05 };

    #[test]
    fn plain_levels() {
        assert_eq!(level(0.1, &RULE, Lod::Dot), Lod::Dot);
        assert_eq!(level(0.45, &RULE, Lod::Dot), Lod::Label);
        assert_eq!(level(2.0, &RULE, Lod::Dot), Lod::Card, "一下跳过两级");
        assert_eq!(level(0.01, &RULE, Lod::Card), Lod::Dot);
    }

    #[test]
    fn hysteresis_band_keeps_previous_level() {
        assert_eq!(level(0.32, &RULE, Lod::Dot), Lod::Dot, "刚过阈值还不上去");
        assert_eq!(level(0.32, &RULE, Lod::Label), Lod::Label);
        assert_eq!(level(0.28, &RULE, Lod::Label), Lod::Label, "刚低于阈值还不下来");
        assert_eq!(level(0.24, &RULE, Lod::Label), Lod::Dot);
        assert_eq!(level(0.62, &RULE, Lod::Label), Lod::Label);
        assert_eq!(level(0.58, &RULE, Lod::Card), Lod::Card);
    }
}
