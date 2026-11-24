//! token 数的粗估：中日韩等非 ASCII 字母数字一字一个，英文数字按"词"（连续的 ASCII 字母数字）算，系数在设置里。
//! 够做预算截断用；不引分词库。

use crate::settings::TokenSettings;

pub fn estimate(text: &str, s: &TokenSettings) -> f32 {
    let (mut chars, mut words, mut in_word) = (0u32, 0u32, false);
    for c in text.chars() {
        let ascii_word = c.is_ascii_alphanumeric();
        if ascii_word && !in_word {
            words += 1;
        }
        in_word = ascii_word;
        if !ascii_word && !c.is_ascii() && c.is_alphanumeric() {
            chars += 1;
        }
    }
    chars as f32 * s.per_char + words as f32 * s.per_word
}
