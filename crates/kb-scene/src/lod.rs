//! 语义缩放的级别规则（design/visual.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。
//! 级别之间的过渡不在这里：级别一变，目标样式就变，kb-motion 负责把它过渡过去。
//! 白板上只有标签级和卡片级（点级退出白板，design/space.md 规则 3）。
//! 远看三档（restyle-v3.md 2.8）另按卡片正文的屏上像素切：近看 → 中间档（居中标题）→ 地图档（连线深一档）。
//! 远看的标题写多大（`title_room`）也在这里：卡上的标题和"框里的卡还读不读得出、要不要收成一块"（walk.rs）同一条规矩。

use kb_theme::{Lod, TextStyle, theme::LodRule};

const LEVELS: [Lod; 2] = [Lod::Label, Lod::Card];

/// 远看三档：近看原样缩小；中间档、地图档每张卡只剩面 + 居中标题（标题读得出才写），地图档的连线深一档。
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

/// 远看标题在 size（纸在屏上的宽高，逻辑像素）的纸上最大能写多大（逻辑像素，还没按 title_px 封顶）：
/// 一行至少写得下 title_chars 个字（占宽 title_room[0]），title 的几行（max_lines）放得进高的 title_room[1]。
/// 和纸的大小成正比，所以世界单位的纸代进来就是"缩放 1 时多大"，乘缩放就是屏上字号。
pub fn title_room(size: [f32; 2], title: &TextStyle, rule: &LodRule) -> f32 {
    let [rw, rh] = rule.title_room;
    (size[0] * rw / rule.title_chars).min(size[1] * rh / (title.max_lines.max(1.0) * title.line_height))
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

    const RULE: LodRule = LodRule { label_to_card: 0.6, hysteresis: 0.05, middle: 7.0, map: 4.2, band: 0.2, title_px: 12.0, title_chars: 3.0, title_room: [0.84, 0.8], title_max: 22.0, title_weight: 600.0, strip: 0.08, strip_color: kb_theme::ColorRef::Slot(kb_theme::Slot("solid")), read: 9.0, flat: 12.0, corner: 4.0 };

    #[test]
    fn two_levels_with_hysteresis() {
        assert_eq!(level(0.01, &RULE, Lod::Card), Lod::Label, "没有点级");
        assert_eq!(level(2.0, &RULE, Lod::Label), Lod::Card);
        assert_eq!(level(0.62, &RULE, Lod::Label), Lod::Label, "刚过阈值还不上去");
        assert_eq!(level(0.58, &RULE, Lod::Card), Lod::Card, "刚低于阈值还不下来");
    }
}
