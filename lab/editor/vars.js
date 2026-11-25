// 主题 → CSS 变量。编辑页样张的版面是 HTML，长相仍然只来自 assets/theme/default.toml 的
// [ui.sidebar*] [ui.page*] [ui.chat*] [motion.page]，所以这里是唯一把主题翻成 CSS 的地方。

import { css } from '../color.js';

// 一份文字样式 { size, weight, color, opacity, line_height, font } → 两个变量：字体简写和颜色。
function text(out, name, ts, fallbackFont) {
  if (!ts) return;
  out[`--${name}-font`] = `${ts.weight} ${ts.size}px/${ts.line_height} ${ts.font ?? fallbackFont}`;
  out[`--${name}-color`] = css(ts.color, ts.opacity ?? 1);
}

const shadow = (theme, s) => (s ? `0 ${s.dy}px ${s.blur}px ${css(theme.color(s.color))}` : 'none');

export function applyTheme(theme, root = document.documentElement) {
  const ui = theme.ui;
  const c = (s) => css(theme.color(s));
  const font = theme.global.font;
  const v = {
    '--paper': c(theme.global.background),
    '--mono': theme.global.font_mono,
    '--font': font,
    '--line': c(ui.divider.stroke.color),
    '--soft': c(ui.state.hover.fill),
    '--accent': c(ui.state.selected.fill),
    '--hover-ms': `${theme.transition('hover').ms}ms`,

    '--side-fill': c(ui.sidebar.fill),
    '--side-line': c(ui.sidebar.stroke.color),
    '--side-shadow': shadow(theme, ui.sidebar.shadow),
    '--side-w': `${ui.sidebar.size[0]}px`,
    '--side-w-open': `${ui.sidebar.size[1]}px`,
    '--side-pad': `${ui.sidebar.padding}px`,
    '--item-h': `${ui.sidebar_item.size[1]}px`,
    '--item-r': `${ui.sidebar_item.radius}px`,
    '--item-pad': `${ui.sidebar_item.padding}px`,
    '--item-on': c(ui.sidebar_item_selected.fill),
    '--item-on-color': c(ui.sidebar_item_selected.title.color),
    '--dot': c(ui.sidebar_item.accent),

    '--chat-w': `${ui.chat.size[0]}px`,
    '--chat-fill': c(ui.chat.fill),
    '--chat-pad': `${ui.chat.padding}px`,
    '--chat-head-h': `${ui.chat_head.size[1]}px`,
    '--bubble': c(ui.chat_bubble.fill),
    '--bubble-r': `${ui.chat_bubble.radius}px`,
    '--bubble-pad': `${ui.chat_bubble.padding}px`,
    '--bubble-w': `${ui.chat_bubble.size[0]}px`,
    '--input-h': `${ui.input.size[1]}px`,
    '--input-r': `${ui.input.radius}px`,
    '--input-fill': c(ui.input.fill),

    '--page-fill': c(ui.page.fill),
    '--page-line': c(ui.page.stroke.color),
    '--page-r': `${ui.page.radius}px`,
    '--page-shadow': shadow(theme, ui.page.shadow),
    '--col-w': `${ui.page.size[0]}px`,
    '--col-pad': `${ui.page.padding}px`,
    '--mark': css(theme.color(theme.t.stroke.highlighter.color), 0.28),
  };
  text(v, 'side-item', ui.sidebar_item.title, font);
  text(v, 'chat-head', ui.chat_head.title, font);
  text(v, 'chat-text', ui.chat_text.body, font);
  text(v, 'hint', ui.input_hint.title, font);
  text(v, 'page-title', ui.page.title, font);
  text(v, 'page-body', ui.page.body, font);
  text(v, 'page-tag', ui.page.tag, font);
  text(v, 'h2', ui.page_heading.title, font);
  text(v, 'h3', ui.page_heading.body, font);
  for (const [k, x] of Object.entries(v)) root.style.setProperty(k, x);
}
