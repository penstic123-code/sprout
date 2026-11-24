//! Server-Sent Events 的最小解析：只取 `data:` 行，空行结束一个事件。Messages API 的事件类型写在 data 的 JSON 里，不需要 `event:` 行。
//! 读的时候可能超时（调用方借短超时轮询取消）：半行和已收的 data 留在结构里，超时后接着读不丢字节。

use std::io::BufRead;

pub struct Sse<R> {
    r: R,
    /// 按字节收：半个汉字在超时处被切开时，转成字符串会丢字节。
    line: Vec<u8>,
    data: String,
}

impl<R: BufRead> Sse<R> {
    pub fn new(r: R) -> Sse<R> {
        Sse { r, line: Vec::new(), data: String::new() }
    }

    /// 读下一个事件的 data 文本；流结束返回 `Ok(None)`；超时返回 `TimedOut`，再调一次接着读。
    pub fn next_data(&mut self) -> std::io::Result<Option<String>> {
        loop {
            if self.r.read_until(b'\n', &mut self.line)? == 0 {
                return Ok((!self.data.is_empty()).then(|| std::mem::take(&mut self.data)));
            }
            let text = String::from_utf8_lossy(&self.line).into_owned();
            self.line.clear();
            let l = text.trim_end_matches(['\r', '\n']);
            if l.is_empty() {
                if !self.data.is_empty() {
                    return Ok(Some(std::mem::take(&mut self.data)));
                }
            } else if let Some(d) = l.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(d.strip_prefix(' ').unwrap_or(d));
            }
        }
    }
}
