// j 的日程屏（s=plan&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-plan.css，只用 material.css 的 body.vj 令牌。
SCREENS.plan = () => {
  $('main').innerHTML = '<div style="padding:80px;font:var(--t-page);color:var(--ink-3)">日程</div>';
};
