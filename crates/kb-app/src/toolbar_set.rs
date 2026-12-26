//! 工具条上有哪些工具、按什么顺序：工具名单只在这里一份（条、"⋯"菜单、自定义的备选架都从它出），
//! 加上用户的摆法 `Layout`（设置 `[toolbar] bar`，没写 = 默认）。选取和"⋯"永远在条上、不进名单；其余都能上条或收进"⋯"。
//! 只管数据和规则（谁在条上、拖到哪），不画、不认点击（toolbar.rs）。

use kb_scene::ui::InkTool;
use kb_ui::Icon;

/// 一项点了做什么：换工具，或做一件一次性的事（叫出收集盒、放传送门、选附件、撤销）。
#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    Tool(InkTool),
    Inbox,
    Portal,
    Attach,
    Undo,
}

/// 名单里的一项：键（`[toolbar] tags` 的键、kb-ui id、settings 里存的名字）、做什么、图标、默认在不在条上、是不是"字形钮"（淡一档，竖线后面那种）。
pub struct Entry {
    pub key: &'static str,
    pub item: Item,
    pub icon: Icon,
    pub default_on: bool,
    pub glyph: bool,
}

const fn e(key: &'static str, item: Item, icon: Icon, default_on: bool) -> Entry {
    Entry { key, item, icon, default_on, glyph: matches!(item, Item::Inbox | Item::Undo) }
}

/// 全部能自定义的工具（顺序 = 默认条上的顺序，也是"⋯"菜单和备选架里的顺序）。
pub const ENTRIES: [Entry; 12] = [
    e("card", Item::Tool(InkTool::Card), Icon::Card, true),
    e("brush", Item::Tool(InkTool::Brush), Icon::Pen, true),
    e("text", Item::Tool(InkTool::Text), Icon::Text, true),
    e("board", Item::Tool(InkTool::Board), Icon::Board, true),
    e("inbox", Item::Inbox, Icon::Inbox, true),
    e("undo", Item::Undo, Icon::Undo, true),
    e("eraser", Item::Tool(InkTool::Eraser), Icon::Eraser, false),
    e("deco", Item::Tool(InkTool::Deco), Icon::Deco, false),
    e("lasso", Item::Tool(InkTool::Lasso), Icon::Lasso, false),
    e("sheet", Item::Tool(InkTool::Sheet), Icon::Rows, false),
    e("portal", Item::Portal, Icon::Portal, false),
    e("image", Item::Attach, Icon::Clip, false),
];

pub fn entry(key: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.key == key)
}

/// 条上（选取之后、"⋯"之前）依次放哪些工具。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout(Vec<&'static str>);

impl Default for Layout {
    fn default() -> Self {
        Self(ENTRIES.iter().filter(|e| e.default_on).map(|e| e.key).collect())
    }
}

impl Layout {
    /// 从设置里存的名字读：不认识的（被删掉的工具）、重复的忽略；没写过（None）是默认。
    pub fn read(keys: Option<&[String]>) -> Self {
        let Some(keys) = keys else { return Self::default() };
        let mut out: Vec<&'static str> = Vec::new();
        for e in keys.iter().filter_map(|k| entry(k)) {
            if !out.contains(&e.key) {
                out.push(e.key);
            }
        }
        Self(out)
    }

    /// 存进设置的名字。
    pub fn keys(&self) -> Vec<String> {
        self.0.iter().map(|k| (*k).to_string()).collect()
    }

    pub fn bar(&self) -> &[&'static str] {
        &self.0
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains(&key)
    }

    /// 不在条上的（"⋯"菜单、备选架），名单顺序。
    pub fn rest(&self) -> impl Iterator<Item = &'static Entry> + '_ {
        ENTRIES.iter().filter(|e| !self.has(e.key))
    }

    /// 放到条尾。
    pub fn pin(&mut self, key: &str) {
        if let Some(e) = entry(key).filter(|e| !self.has(e.key)) {
            self.0.push(e.key);
        }
    }

    /// 收回"⋯"。
    pub fn unpin(&mut self, key: &str) {
        self.0.retain(|k| *k != key);
    }

    /// 把 key 挪到条上第 to 格（拖动排序）。
    pub fn move_to(&mut self, key: &str, to: usize) {
        if let Some(from) = self.0.iter().position(|k| *k == key) {
            let k = self.0.remove(from);
            self.0.insert(to.min(self.0.len()), k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 存进 settings.toml 再读回来是同一个摆法；不认识的名字和重复的被忽略；没写过就是默认。
    #[test]
    fn layout_round_trips_through_settings() {
        let dir = std::env::temp_dir().join(format!("kb-toolbar-layout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = Layout::default();
        l.unpin("undo");
        l.pin("lasso");
        l.move_to("lasso", 0);
        let arr = toml::Value::Array(l.keys().into_iter().map(toml::Value::String).collect());
        kb_settings::set(&dir, &["toolbar", "bar"], arr).unwrap();
        let look = crate::settings::Look::load(Some(&dir)).unwrap();
        assert_eq!(Layout::read(look.toolbar.as_deref()), l);
        assert_eq!(l.bar()[0], "lasso");
        let junk = ["gone".to_string(), "brush".into(), "brush".into(), "select".into()];
        assert_eq!(Layout::read(Some(&junk)).bar(), ["brush"]);
        assert_eq!(Layout::read(None), Layout::default());
        assert!(Layout::default().has("inbox"));
        assert!(entry("inbox").is_some_and(|e| e.glyph));
        std::fs::remove_dir_all(&dir).ok();
    }
}
