//! 标题自动链接的离屏截图（`kb-app --link-shots <目录>`）：聊天里 AI 和用户的话提到了库里卡片的标题（有的是别名），
//! 画成淡淡的链接；再来一张点开其中一个后浮出的卡片预览。两种窗口。别名只加在内存里的快照上（不写库）。

use std::{path::Path, sync::Arc};

use kb_domain::Snapshot;

use crate::{
    chat::{ChatPane, Entry},
    shots::{SIZES, Shooter},
    themes::Files,
};

pub fn run(snap: &Snapshot, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut s0 = snap.clone();
    // 取库里三张标题较长、有正文的卡；第三张加一个别名。
    let mut cards: Vec<_> = s0.nodes.values().filter(|n| n.title.chars().count() >= 3 && !n.body.trim().is_empty()).map(|n| n.id).collect();
    cards.sort();
    let names: Vec<String> = cards.iter().take(3).map(|id| s0.nodes[id].title.clone()).collect();
    s0.nodes.get_mut(&cards[2]).expect("卡在库里").aliases = vec!["那个别名".into()];
    let ask = format!("我想复习一下{}，和{}有什么关系？", names[0], names[1]);
    let answer = format!("先看**{}**：它是{}的基础。\n- 也可以回头翻翻{}（也就是那个别名）\n- 提到 `{}` 的地方不链，代码不算", names[0], names[1], names[2], names[0]);
    let s0 = Arc::new(s0);
    let mut s = Shooter::new(&s0, dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let entries = vec![Entry::User(ask.clone()), Entry::Ai(answer.clone())];
        let mut pane = ChatPane { entries: entries.clone(), ..ChatPane::default() };
        crate::chat_shots::shoot(&mut s, &s0, &theme, size, &format!("link-{tag}"), &mut pane, &[]);
        // 点开第一个链接：面板贴在文字下面（位置是截图固定的一处，真实使用时是被点的那段文字）。
        let mut pane = ChatPane { entries, ..ChatPane::default() };
        crate::chat_shots::shoot(&mut s, &s0, &theme, size, &format!("link-open-{tag}"), &mut pane, &[|p| p.links.open(0, [120.0, 250.0, 220.0, 272.0])]);
    }
}
