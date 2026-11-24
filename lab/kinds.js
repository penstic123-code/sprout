// 功能注册表（plan.md 5.2a）：内容是什么。每个功能只声明自己有哪些内容槽，不管长相；
// 长相是皮肤的事，任何功能都能穿任何皮肤。显示名和默认皮肤写在主题 [kind.<名>] 里。
//
// 内容槽：title 标题、body 正文、items 清单项、image 图片、source 来源、formula 公式、
// sub 副标题、count 数量、mark 角标字（问号章）。

export const KINDS = {
  note: ['title', 'body'],
  concept: ['title', 'body'],
  question: ['mark', 'title', 'body'],
  todo: ['title', 'items'],
  quote: ['title', 'body', 'source'],
  definition: ['title', 'sub', 'body'],
  image: ['image', 'title'],
  formula: ['title', 'formula'],
  topic: ['title', 'count'],
  group: ['title', 'count', 'body'],
};
