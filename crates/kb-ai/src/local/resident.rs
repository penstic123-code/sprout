//! 常驻的本机 CLI 进程（design/chat-ai.md「本机 CLI」常驻一条）：聊天不再每句话重起 CLI 和 kb-mcp（起一次要几秒），
//! 说完一轮进程留着，下一句接着写进它的标准输入。去留只有一条规则：放着的进程接的就是这一轮要续的那个 CLI 会话、并且还活着，
//! 就用它；否则结束它，现起一个。换连接、换模型或强度、换系统提示都会重建 `Chat`，连同这里放着的进程一起丢掉。

use std::sync::Mutex;

use super::{process::Running, Files};

/// 起好的一个 CLI 进程和跟着它的东西。丢掉 = 结束它的进程树（`Running::drop`），再删它的临时文件（字段按声明顺序丢）。
pub(crate) struct Proc {
    pub(super) running: Running,
    /// 它起的 kb-mcp 出示的令牌：起进程时定，每轮以它开当轮的凭据（`Engine::grant`）。
    pub(super) key: String,
    /// 它接着的 CLI 会话：起它时续的那个（新对话是 None），说过话后是 CLI 报的会话 id。
    pub(super) conversation: Option<String>,
    pub(super) _files: Files,
}

/// 放常驻进程的一格，一个聊天（`LocalCli`）一格。一轮开始时取走、说完放回：两轮同时跑也不互相等，后放回的顶掉先放回的。
#[derive(Default)]
pub(crate) struct Slot(Mutex<Option<Proc>>);

impl Slot {
    /// 取出接着 `conversation` 的、还活着的那个；放着的是别的对话的或已经死了的，就此丢掉。
    pub(crate) fn take(&self, conversation: Option<&str>) -> Option<Proc> {
        let mut proc = self.0.lock().expect("常驻进程锁坏了").take()?;
        (proc.conversation.as_deref() == conversation && proc.running.alive()).then_some(proc)
    }

    /// 放回（顶掉的那个随之结束）。
    pub(crate) fn put(&self, proc: Proc) {
        // 绑到变量上：锁在这一句末就放开，旧进程等到函数末尾才丢（杀进程树、等它退出），不拿着锁等。
        let _old = self.0.lock().expect("常驻进程锁坏了").replace(proc);
    }
}
