// 编辑页的设置（对应 settings.toml，用户可改）：按住哪个键用鼠标画、哪个键切铺满 / 一半、哪个键关页。
// 只是数据；读按键的地方都查这里，改设置不用改代码。
export const SETTINGS = {
  drawKey: 'Alt', // 'Alt' 或 'Space'
  drawKeys: [['Alt', 'Alt'], ['Space', '空格']],
  halfKey: { key: '\\', ctrl: true }, // Ctrl + \
  closeKey: { key: 'Escape' },
};

export const matches = (e, k) => e.key === k.key && !!k.ctrl === (e.ctrlKey || e.metaKey);
