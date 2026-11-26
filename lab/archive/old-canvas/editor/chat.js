// 左边的聊天栏：样张里只是静态的几条消息，表示编辑页打开时聊天还在。
const LOG = [
  ['me', '平行结构那张卡帮我补两个例句'],
  ['ai', '加了两句，放在「为什么要平行」下面：名词对名词、动词对动词各一句。'],
  ['me', '再找找我以前记过的相关笔记'],
  ['ai', '「写作清单」和「本周练习」都引用了它，已经列在页面底部的反向链接里。'],
];

export function mountChat(el) {
  const msgs = LOG.map(([who, t]) => `<p class="${who}">${t}</p>`).join('');
  el.innerHTML = `<div class="head">英语写作</div><div class="log">${msgs}</div><div class="input">问点什么…</div>`;
}
