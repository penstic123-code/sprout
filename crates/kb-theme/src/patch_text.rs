//! 浮条对样式覆盖文本的改法（区域、实例的 `style`，主题 NodePatch 的 TOML）：只动自己的键，别的键原样留下。
//! 放在主题这边，因为覆盖的格式归主题管；命令层（style 命令）只存文本、不认识主题。预览也走它：同一个 `apply`，只是结果不写库。
//! 合并本身是 `kb_settings::set_key`（命令层 `set_cover` 同用）。
//! 旧覆盖的升级（`upgrade`）也在这里：读（`Theme::parse_patch`）和写（`PatchEdit::apply`）都过它，旧文件不用回填。

use toml::{Table, Value};

/// 2026-12 以前"色带""大标题"是皮肤（`skin = "header-band"` / `"title-fill"`），现在是标题装饰（`heading = "band"` / `"big"`）：
/// 标题怎么装饰只由 heading 一个键定，类型（皮肤）不管标题。旧名只在这张表里。
const TITLE_SKINS: [(&str, &str); 2] = [("header-band", "band"), ("title-fill", "big")];

/// 把一份覆盖里的旧"标题皮肤"换成标题装饰：去掉 skin；heading 没写才补上（写了的是用户后来显式挑的，它说了算）。
pub(crate) fn upgrade(t: &mut Table) {
    let Some(&(_, heading)) = t.get("skin").and_then(Value::as_str).and_then(|s| TITLE_SKINS.iter().find(|(old, _)| *old == s)) else { return };
    t.remove("skin");
    t.entry("heading").or_insert_with(|| Value::String(heading.into()));
}

/// 浮条上点（或指着）的一个选项：每个都只写一个键，名字 None = 清掉这个键（回到默认）。
#[derive(Clone, Debug, PartialEq)]
pub enum PatchEdit {
    /// 颜色：色板名或自选的 "#rrggbb"；None = 跟框走（卡）/ 回到默认（区域）。
    Tint(Option<String>),
    /// 卡面（[face.<名>]）、标题装饰（[heading.<名>]）、标题装饰色（色板名或 "#rrggbb"）、卡片装饰（[skin.<名>]）、字号档（[text.<名>]）。
    Face(Option<String>),
    Heading(Option<String>),
    HlTint(Option<String>),
    Skin(Option<String>),
    Text(Option<String>),
    /// 区域样式（[frame.look.<名>]）；None = [frame] 本身（托盘）。
    Frame(Option<String>),
    /// 区域封面（None = 板内首图，Some("text") = 仅文字大标题，Some("files/...") = 自定义大封面图）。
    Cover(Option<String>),
}

impl PatchEdit {
    fn key(&self) -> (&'static str, Option<&str>) {
        match self {
            PatchEdit::Tint(v) => ("tint", v.as_deref()),
            PatchEdit::Face(v) => ("face", v.as_deref()),
            PatchEdit::Heading(v) => ("heading", v.as_deref()),
            PatchEdit::HlTint(v) => ("hl_tint", v.as_deref()),
            PatchEdit::Skin(v) => ("skin", v.as_deref()),
            PatchEdit::Text(v) => ("text", v.as_deref()),
            PatchEdit::Frame(v) => ("frame", v.as_deref()),
            PatchEdit::Cover(v) => ("cover", v.as_deref()),
        }
    }

    /// 在覆盖文本 text 上做这一下，返回新文本（一个键都不剩是 None = 没有覆盖）。先升级旧写法（`upgrade`）：
    /// 旧色带卡改类型时色带还在（变成 heading），不被新皮肤冲掉。原来的文本解析不了就不改（Err）：那是用户手写的，不能被浮条冲掉。
    pub fn apply(&self, text: Option<&str>) -> Result<Option<String>, String> {
        let (key, value) = self.key();
        let mut t: Table = text.map_or(Ok(Table::new()), str::parse).map_err(|e| e.to_string())?;
        upgrade(&mut t);
        kb_settings::set_key((!t.is_empty()).then(|| t.to_string()).as_deref(), key, value)
    }
}

#[cfg(test)]
mod tests {
    use super::PatchEdit::{Face, Frame, Skin, Tint};

    /// 只动自己的键；清到一个键都不剩就是没有覆盖；手写的、解析不了的文本不动。
    #[test]
    fn keeps_other_keys() {
        let faced = Face(Some("sticky".into())).apply(None).unwrap();
        let tinted = Tint(Some("#aabbcc".into())).apply(faced.as_deref()).unwrap().unwrap();
        assert!(tinted.contains("face = \"sticky\"") && tinted.contains("tint = \"#aabbcc\""));
        let cleared = Tint(None).apply(Some(&tinted)).unwrap();
        assert_eq!(cleared.as_deref().map(str::trim), Some("face = \"sticky\""));
        assert_eq!(Face(None).apply(cleared.as_deref()).unwrap(), None);
        assert!(Frame(None).apply(Some("tint = ")).is_err());
    }

    /// 旧"色带"皮肤卡改类型：色带变成标题装饰留下，新类型照写。
    #[test]
    fn old_title_skin_survives_type_change() {
        let t = Skin(Some("code".into())).apply(Some("skin = \"header-band\"")).unwrap().unwrap();
        assert!(t.contains("heading = \"band\"") && t.contains("skin = \"code\""), "{t}");
    }
}
