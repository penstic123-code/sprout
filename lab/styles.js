// 风格清单：文件名和面板里显示的名字。加一种风格 = 在 assets/theme/styles/ 放一份 .toml + 这里加一行。
// 每份风格只写和 assets/theme/default.toml 不同的部分，读的时候盖在 default 上面（Rust 的 kb-app --style 同一规则）。
export const THEMES = [
  ['default', '默认'],
  ['chalk', '黑板粉笔'],
  ['blueprint', '蓝图'],
  ['kraft', '牛皮纸剪贴簿'],
  ['ink', '水墨'],
  ['bauhaus', '包豪斯'],
  ['riso', '双色印刷'],
  ['sketch', '线描手账（待升默认）'],
];
