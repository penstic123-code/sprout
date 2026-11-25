//! 调色盘对样式覆盖文本的改法（区域、实例的 `style`，主题 NodePatch 的 TOML）：只动自己的键，别的键原样留下。
//! 放在主题这边，因为覆盖的格式和 "@bg" 这类写法归主题管；命令层（style 命令）只存文本、不认识主题。
//! 用的是 toml 的表：改过的文本里键按字母排、注释不保留（工作区没有 toml_edit，为这点不加依赖）。

use toml::{Table, Value};

use crate::{ColorRef, NodePatch, Slot};

/// 色纸的写法：纸取所在色板的 bg。
const PAPER: &str = "@bg";

/// 调色盘上点的一块。
#[derive(Clone, Debug, PartialEq)]
pub enum PatchEdit {
    /// 涂一种纸色（色板名）；None = 纸白，清掉颜色。
    Paper(Option<String>),
    /// 换皮肤；None = 自动，回到功能的默认皮肤。
    Skin(Option<String>),
}

impl PatchEdit {
    /// 在覆盖文本 text 上做这一下，返回新文本（一个键都不剩是 None = 没有覆盖）。
    /// 原来的文本解析不了就不改（Err）：那是用户手写的，不能被调色盘冲掉。
    /// 涂色 = 选色板（tint，元信息的小点跟着换墨色）+ 纸取色纸（fill = "@bg"）；
    /// 手写了别的 fill 就只换 tint、不碰 fill（纸色是用户自己定的）。
    pub fn apply(&self, text: Option<&str>) -> Result<Option<String>, String> {
        let mut t: Table = text.map_or(Ok(Table::new()), str::parse).map_err(|e| e.to_string())?;
        match self {
            PatchEdit::Paper(tint) => {
                set(&mut t, "tint", tint.as_deref());
                if t.get("fill").is_none_or(|v| v.as_str() == Some(PAPER)) {
                    set(&mut t, "fill", tint.as_ref().map(|_| PAPER));
                }
            }
            PatchEdit::Skin(skin) => set(&mut t, "skin", skin.as_deref()),
        }
        Ok((!t.is_empty()).then(|| t.to_string()))
    }
}

fn set(t: &mut Table, key: &str, v: Option<&str>) {
    match v {
        Some(v) => t.insert(key.to_string(), Value::String(v.to_string())),
        None => t.remove(key),
    };
}

/// 覆盖 p 涂的是哪种纸色：选了色板、且 fill 是色纸才算；否则是纸白（None）。
pub fn painted(p: &NodePatch) -> Option<&str> {
    p.tint.as_deref().filter(|_| matches!(p.fill, Some(ColorRef::Slot(Slot::Bg))))
}

#[cfg(test)]
mod tests {
    use super::PatchEdit::{Paper, Skin};

    /// 涂色不冲掉皮肤，清掉颜色也不冲掉皮肤；全清就是没有覆盖；手写的 fill、解析不了的文本都不动。
    #[test]
    fn keeps_other_keys() {
        let skinned = Skin(Some("sticky".into())).apply(None).unwrap();
        let painted = Paper(Some("sage".into())).apply(skinned.as_deref()).unwrap().unwrap();
        assert!(painted.contains("skin = \"sticky\"") && painted.contains("tint = \"sage\"") && painted.contains("fill = \"@bg\""));
        let cleared = Paper(None).apply(Some(&painted)).unwrap();
        assert_eq!(cleared.as_deref().map(str::trim), Some("skin = \"sticky\""));
        assert_eq!(Skin(None).apply(cleared.as_deref()).unwrap(), None);
        let own = Paper(Some("sage".into())).apply(Some("fill = \"#FFEEDD\"")).unwrap().unwrap();
        assert!(own.contains("#FFEEDD") && own.contains("tint = \"sage\""));
        assert!(Paper(None).apply(Some("tint = ")).is_err());
    }
}
