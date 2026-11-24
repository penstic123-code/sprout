//! Server-Sent Events 的最小解析：只取 `data:` 行，空行结束一个事件。Messages API 的事件类型写在 data 的 JSON 里，不需要 `event:` 行。
//! 推式：调用方每收到一块字节就 `push`，再反复 `next_data` 取出已经收齐的事件；半行留在缓冲里等下一块，所以网络怎么切块都不丢字节。

#[derive(Default)]
pub struct Sse {
    /// 按字节收：半个汉字在块边界被切开时，转成字符串会丢字节。
    buf: Vec<u8>,
    data: String,
}

impl Sse {
    pub fn push(&mut self, chunk: &[u8]) {
        self.buf.extend_from_slice(chunk);
    }

    /// 取下一个收齐的事件的 data 文本；`None` = 还要更多字节。
    pub fn next_data(&mut self) -> Option<String> {
        while let Some(at) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=at).collect();
            if let Some(d) = self.line(&line) {
                return Some(d);
            }
        }
        None
    }

    /// 流结束：把没有以换行收尾的最后一行和没有空行收尾的事件也交出来。
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        self.line(&rest).or_else(|| (!self.data.is_empty()).then(|| std::mem::take(&mut self.data)))
    }

    fn line(&mut self, raw: &[u8]) -> Option<String> {
        let text = String::from_utf8_lossy(raw);
        let l = text.trim_end_matches(['\r', '\n']);
        if l.is_empty() {
            return (!self.data.is_empty()).then(|| std::mem::take(&mut self.data));
        }
        if let Some(d) = l.strip_prefix("data:") {
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(d.strip_prefix(' ').unwrap_or(d));
        }
        None
    }
}
