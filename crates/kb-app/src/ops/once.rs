//! 每个库只跑一次的整理（旧库补新规矩）：跑完在 `.kb/` 里留个标记，之后打开不再跑。

use serde_json::json;

use super::Worker;

/// 标记：旧库里嵌着的子白板补过色了（命令 `tint_boards`，规矩在 kb-command board_tint.rs）。
const TINT_BOARDS: &str = ".kb/board-tints";

impl Worker {
    /// 子白板补色：用 act，算一次用户动作进撤销栈（一次撤销全还原）。命令失败不留标记，下次打开再试。
    pub(super) fn tint_boards_once(&mut self) {
        let mark = self.vault.join(TINT_BOARDS);
        if mark.exists() {
            return;
        }
        if self.act("tint_boards", json!({})).is_some() {
            _ = std::fs::write(mark, "");
        }
    }
}
