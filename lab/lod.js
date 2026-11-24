// 语义缩放的级别规则（plan.md 5.3），和 kb-scene/src/lod.rs 同一个算法：
// （屏幕缩放、阈值、上一级）→ 这一级。级别之间的过渡交给 motion.js。

export const LEVELS = ['dot', 'label', 'card'];

export function level(zoom, rule, prev) {
  const p = LEVELS.indexOf(prev);
  // 每条分界线单独看：原来在线上方的，要低于 线-h 才下来；原来在下方的，要高于 线+h 才上去。
  const above = [rule.dot_to_label, rule.label_to_card].filter((b, i) =>
    p > i ? zoom >= b - rule.hysteresis : zoom >= b + rule.hysteresis,
  ).length;
  return LEVELS[above];
}
