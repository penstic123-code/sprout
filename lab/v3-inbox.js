// j 的收集盒屏（s=inbox&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-inbox.css，只用 material.css 的 body.vj 令牌。
SCREENS.inbox = () => {
  $('main').innerHTML = '<div style="padding:80px;font:var(--t-page);color:var(--ink-3)">收集盒</div>';
};
