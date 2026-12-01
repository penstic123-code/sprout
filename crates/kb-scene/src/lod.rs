//! 语义缩放的级别规则（design/visual.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。
//! 级别之间的过渡不在这里：级别一变，目标样式就变，kb-motion 负责把它过渡过去。
//! 白板上只有标签级和卡片级（点级退出白板，design/space.md 规则 3）。
//! 远看三档（restyle-v3.md 2.8）另按卡片正文的屏上像素切：近看 → 中间档（居中标题）→ 地图档（连线深一档）。
//! 远看的标题写多大（`title_room`）也在这里：卡上的标题和"框里的卡还读不读得出、要不要收成一块"（walk.rs）同一条规矩。

use kb_theme::{Lod, TextStyle, theme::LodRule};

use crate::measure;

const LEVELS: [Lod; 2] = [Lod::Label, Lod::Card];

/// 远看三档：近看原样缩小；中间档、地图档每张卡正文不画、标题放大（标题读得出才写，glance.rs），地图档的连线深一档。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Far {
    Map,
    Middle,
    #[default]
    Near,
}

const FARS: [Far; 3] = [Far::Map, Far::Middle, Far::Near];

/// 正文在屏上 `body_px` 逻辑像素时是哪一档（两道门槛 [lod] map < middle，各带回差 band）。
/// 按屏上大小不按缩放倍数：换了正文字号，切换点跟着走（ui-redesign.md「远看规矩」）。
pub fn far(body_px: f64, rule: &LodRule, prev: Far) -> Far {
    let prev = FARS.iter().position(|l| *l == prev).unwrap_or(2);
    FARS[step(body_px, &[rule.map as f64, rule.middle as f64], rule.band as f64, prev)]
}

/// 远看标题在 size（纸的宽高）的纸上能写的那一块：[宽, 高] = 纸的 title_room 成。卡上的标题（glance.rs）和
/// "框里的卡标题写不写得全"（space.rs `titles`）都按它量，同一个数。
pub fn title_room(size: [f32; 2], rule: &LodRule) -> [f32; 2] {
    [size[0] * rule.title_room[0], size[1] * rule.title_room[1]]
}

/// 标题的字号（单位同 room）：整句写进 room 的最大字号（measure.rs `fit`，side 见那里），封顶 cap。和缩放无关，所以标题
/// 按它排一次、缩放时整组跟着物件缩放、断行不变（glance.rs）；框收不收（space.rs `titles`）也按它，同一个数。
pub fn title_size(text: &str, t: &TextStyle, room: [f32; 2], side: f32, cap: f32) -> f32 {
    (measure::fit(text, t.tracking, t.line_height, room[1] / room[0], side) * room[0]).min(cap)
}

/// 卡和封面标题的封顶（纸的单位）：title_max × 正文字号 / middle——中间档从正文屏上 middle 像素开始，那一刻标题屏上正好不超过
/// title_max，再往小缩跟着纸一起变小，不用每帧夹。
pub fn title_cap(body: f32, rule: &LodRule) -> f32 {
    rule.title_max * body / rule.middle
}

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

    const RULE: LodRule = LodRule { label_to_card: 0.6, hysteresis: 0.05, middle: 7.0, map: 4.2, band: 0.2, title_room: [0.84, 0.8], title_max: 22.0, title_weight: 600.0, title_min: 7.0, badge_min: 7.0, plain: 40.0, check: [0.72, 1.15], mark: 0.55, read: 9.0, flat: 12.0, corner: 4.0 };

    #[test]
    fn two_levels_with_hysteresis() {
        assert_eq!(level(0.01, &RULE, Lod::Card), Lod::Label, "没有点级");
        assert_eq!(level(2.0, &RULE, Lod::Label), Lod::Card);
        assert_eq!(level(0.62, &RULE, Lod::Label), Lod::Label, "刚过阈值还不上去");
        assert_eq!(level(0.58, &RULE, Lod::Card), Lod::Card, "刚低于阈值还不下来");
    }
}
