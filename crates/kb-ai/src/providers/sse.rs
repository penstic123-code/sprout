//! Server-Sent Events 的最小解析：只取 `data:` 行，空行结束一个事件。Messages API 的事件类型写在 data 的 JSON 里，不需要 `event:` 行。

use std::io::BufRead;

/// 读下一个事件的 data 文本；流结束返回 `Ok(None)`。
pub fn next_data(r: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut data = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok((!data.is_empty()).then_some(data));
        }
        let l = line.trim_end_matches(['\r', '\n']);
        if l.is_empty() {
            if !data.is_empty() {
                return Ok(Some(data));
            }
        } else if let Some(d) = l.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(d.strip_prefix(' ').unwrap_or(d));
        }
    }
}
