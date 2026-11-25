//! 改样式覆盖的文本（区域、实例的 `style`，主题 NodePatch 的 TOML）：只动给出的几个键，别的键原样留下。
//! 放在主题这边，因为覆盖的格式归主题管；命令层（style 命令）只存文本、不认识主题。

use toml::{Table, Value};

/// 在覆盖文本 text 上设或删几个键（值 None = 删掉），返回新文本；一个键都不剩就是 None（= 没有覆盖）。
/// 值都是字符串（色板名、皮肤名、"@bg"）。原来的文本解析不了就当作没有覆盖：画面也是这么对待它的（basis.rs）。
pub fn with_keys(text: Option<&str>, keys: &[(&str, Option<&str>)]) -> Option<String> {
    let mut t: Table = text.and_then(|s| s.parse().ok()).unwrap_or_default();
    for (k, v) in keys {
        match v {
            Some(v) => t.insert(k.to_string(), Value::String(v.to_string())),
            None => t.remove(*k),
        };
    }
    (!t.is_empty()).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::with_keys;

    /// 涂色不冲掉皮肤，清掉颜色也不冲掉皮肤；全清就是没有覆盖。
    #[test]
    fn keeps_other_keys() {
        let skinned = with_keys(None, &[("skin", Some("sticky"))]);
        let painted = with_keys(skinned.as_deref(), &[("tint", Some("sage")), ("fill", Some("@bg"))]).unwrap();
        assert!(painted.contains("skin = \"sticky\"") && painted.contains("tint = \"sage\""));
        let cleared = with_keys(Some(&painted), &[("tint", None), ("fill", None)]);
        assert_eq!(cleared.as_deref().map(str::trim), Some("skin = \"sticky\""));
        assert_eq!(with_keys(cleared.as_deref(), &[("skin", None)]), None);
    }
}
