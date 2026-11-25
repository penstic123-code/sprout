// 嵌套空间样张的可调数字（docs/design/space.md）。设置面板直接改这里的值；
// 看样定下来后，tune 里的进 Rust 的 settings.toml [pivot] / [space]，look 里的进主题 [space]、[frame]。
// 每项：[默认值, 最小, 最大, 步长, 面板上的名字]。

export const TUNE = {
  readable: [8, 4, 16, 0.5, '看清字号'], // 下属卡标题在屏幕上达到这么多像素就展开
  hysteresis: [1.5, 0, 4, 0.25, '回差'], // 收起要再小这么多，防止在阈值附近来回闪
  spacing: [36, 8, 120, 2, '卡间距'], // 框里两张卡之间留的空（框自己的单位）
  frame: [0.5, 0.15, 1, 0.01, '框大小'], // 框随下属数增长的系数（越大框越大、里面的卡越大）
  anim: [500, 0, 1500, 50, '动画毫秒'], // 展开、收起、切视图的时长
};

export const settings = Object.fromEntries(Object.entries(TUNE).map(([k, v]) => [k, v[0]]));
settings.look = 'B'; // 收起的样子：A 名字和数量；B 再加后面叠着的几张纸
settings.view = 'frame'; // frame 框视图 / tree 树状图
settings.stroke = 'crisp'; // crisp 干净墨线 / pencil 主题铅笔笔触

// 外观数字（世界单位按卡所在空间的单位，屏幕像素注明）。
export const LOOK = {
  card: [200, 64], // 普通卡
  pivotCard: [230, 84], // 收起的枢纽卡的比例（树状图里就是这么大）；框视图里按 pivotShare 随框
  pivotShare: 0.6, // 收起的枢纽卡占它框宽的比例
  radius: 10,
  titleSize: 14, // 卡标题字号，展开判断也按它
  tab: [18, 15], // 框标签字号（屏幕像素）：上层、下一层
  tabPad: [10, 5], // 标签内边距（屏幕像素）
  framePad: 0.08, // 框内留白，占框宽的比例
  frameAlpha: [0.45, 0.8], // 框纸色从底色往色板浅底走多少：外层、内层（越往里越实）
  shadow: [6, 1, '#3E3A3512'], // 纸的极淡投影：模糊、下移（屏幕像素）、颜色
  stack: 3, // B 样子后面叠几张纸
  noteMin: 7, // 批注字小于这么多屏幕像素就不画
  portR: 4, // 连接点半径（屏幕像素）
  elbowR: 10, // 折线圆角（屏幕像素）
  pencilMin: 36, // 卡在屏幕上窄于这么多像素时用干净线（省得画不清的抖动）
  tree: { col: 300, row: 76, deep: 0.7 }, // 树状图：一层一列的列宽、行高；第二层卡的缩放
};
