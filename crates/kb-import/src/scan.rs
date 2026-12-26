//! 导入之前先数一遍：按种类有多少，给确认那一行（design/inbox.md 5.1）。只读库外的文件，不碰知识库。
//! 数法和导入同一套认法（tree.rs 的 `Kind`、chat.rs 的内容识别）；对话导出要读内容才知道几段，别的只看名字。
//! 判重要读正文、比库里的卡，这里不做，所以这里的数是"来源里有什么"，不是"会新增多少"。

use std::{fs, path::PathBuf};

use crate::{
    chat,
    tree::{Kind, Tree},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    /// Markdown 和文本。
    pub notes: usize,
    /// 对话导出里的对话段数（进来是草稿）。
    pub chats: usize,
    /// 图片、音视频、PDF、EPUB（被笔记引用的跟着笔记走，不单独成卡）。
    pub attachments: usize,
    /// 认不出、会跳过的文件（读不了的来源也算）。
    pub unknown: usize,
}

impl Counts {
    /// 有没有可导的东西。
    pub fn any(&self) -> bool {
        self.notes + self.chats + self.attachments > 0
    }
}

/// `stop` 返回真就提前收手（界面点了取消）：结果没人要了。
pub fn scan(sources: &[PathBuf], stop: &dyn Fn() -> bool) -> Counts {
    let mut n = Counts::default();
    for source in sources {
        let Ok(tree) = Tree::read(source) else {
            n.unknown += 1;
            continue;
        };
        n.unknown += tree.unknown;
        for (i, e) in tree.entries.iter().enumerate() {
            if stop() {
                return n;
            }
            match e.kind {
                Kind::Markdown | Kind::Text => n.notes += 1,
                Kind::Media(_) | Kind::Pdf | Kind::Epub => n.attachments += 1,
                Kind::Json => match fs::read_to_string(tree.path(i)).ok().and_then(|t| chat::read(&t)) {
                    Some(c) => n.chats += c.len(),
                    None => n.unknown += 1,
                },
            }
        }
    }
    n
}
