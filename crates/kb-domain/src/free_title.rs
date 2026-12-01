//! 自由文字（功能 text）的标题规则：卡上只有正文，标题（文件名、链接用）取正文第一个非空行的前这么多个字。
//! 规则只在这里；界面编辑收口（kb-app edit.rs）和别处要标题时都调它。

/// 标题最多这么多个字。
pub const TITLE_CHARS: usize = 20;

/// 正文第一个非空行（去掉首尾空白）的前 `TITLE_CHARS` 个字；正文全空是空串。
pub fn of(body: &str) -> String {
    body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn first_non_empty_line_capped() {
        assert_eq!(super::of("\n  你好  \n第二行"), "你好");
        assert_eq!(super::of("   \n"), "");
        assert_eq!(super::of(&"字".repeat(30)).chars().count(), super::TITLE_CHARS);
    }
}
