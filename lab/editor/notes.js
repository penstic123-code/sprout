// 样张的笔记内容：每张卡一份 Markdown、所在路径、关系和反向链接。真程序里这些来自笔记文件和库。
const PARALLEL = `# 平行结构

把并列的意思写成同样的语法形式，句子读起来就有节奏，也更好懂。

## 为什么要平行

读者靠形式来猜意思。形式一致，他就知道这几样东西是**同一层级**的。

- 名词对名词：*reading, writing, and speaking*
- 动词对动词：to plan, to draft, and to revise
- 从句对从句：what we said and what we did

## 常见的错

最常见的是动名词和不定式混用，比如 She likes **hiking, to swim, and biking**。改成 hiking, swimming, and biking 就顺了。

> 平行不是修辞技巧，是让读者少费力。

## 练习

把这句改平行：The job requires patience, being careful, and that you know Excel.
`;

export const NOTES = {
  1: {
    md: PARALLEL,
    crumbs: ['英语写作', '句子', '平行结构'],
    relations: [['属于', '句子'], ['相关', '主谓一致'], ['相关', '句子节奏']],
    backlinks: [['写作清单', '交稿前查一遍：并列成分是不是[[平行结构]]。'], ['本周练习', '周三：改写五个不平行的句子。']],
  },
};

// 没写内容的卡：用卡上的标题和正文凑一页。
export function noteOf(node) {
  return NOTES[node.id] ?? {
    md: `# ${node.c.title}\n\n${node.c.body ?? ''}\n`,
    crumbs: ['英语写作', '句子', node.c.title],
    relations: [['属于', '句子']],
    backlinks: [],
  };
}
