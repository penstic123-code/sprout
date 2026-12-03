//! 聊天 AI 的 `organize` 命令在软件里的入口（挂在 `Engine::set_organizer` 上）。
//! 为什么不直接问命令线程：软件内对话走本机 CLI 时，工具调用本身就在命令线程上执行（管道转发），
//! 在那里发请求等回答会等死自己。所以命令线程每转一圈把"整理能不能起、是不是已在跑"公布在这里，
//! 入口只读这份公布的状态当场回答，要起时发一个不要回复的请求（`Request::StartOrganize`），由命令线程走和「现在整理」同一条路。

use std::sync::{mpsc::Sender, Mutex};

use crate::ops::Request;

pub struct Gate {
    tx: Sender<Request>,
    /// Ok(整理是否在跑) / Err(选的连接或设置的问题)。命令线程第一次公布前是"还在启动"。
    state: Mutex<Result<bool, String>>,
}

impl Gate {
    pub fn new(tx: Sender<Request>) -> Self {
        Self { tx, state: Mutex::new(Err("软件还在启动".into())) }
    }

    /// 命令线程公布最新状态。
    pub fn publish(&self, problem: Option<String>, running: bool) {
        *self.state.lock().expect("整理入口锁坏了") = problem.map_or(Ok(running), Err);
    }

    /// `organize` 命令的回答：started / already running，或问题。立刻返回，整理在后台跑。
    pub fn trigger(&self) -> Result<String, String> {
        let mut state = self.state.lock().expect("整理入口锁坏了");
        match &*state {
            Err(problem) => Err(problem.clone()),
            Ok(true) => Ok("already running".into()),
            Ok(false) => {
                self.tx.send(Request::StartOrganize).map_err(|_| "程序正在关闭".to_string())?;
                // 命令线程还没转到下一圈前，再叫一次也是"在跑"，不重复发。
                *state = Ok(true);
                Ok("started".into())
            }
        }
    }
}
