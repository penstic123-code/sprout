//! AI 连接（design/chat-ai.md「连接」）：三条路（Claude 密钥、本机 Claude Code、本机 Codex）各自现在能不能用，和该用哪一条。
//! 选择只有一个（settings.toml `[ai] chat_backend`），聊天和每日整理都按这里的 `using` 走：只用选的那条，能用才用；
//! 不退到别的连接（用户没选的连接不该收到库里的内容）。用不了就是 None：聊天走假模型、不整理；`problem` 说选的那条缺了什么（全局状态条、设置页用）。
//! 检测只在本机：密钥看凭据管理器里有没有；CLI 看找不找得到、它自己说登没登录（不联网、不花额度；慢，在后台查，见 `logins`）。

use crate::{event::Status, settings::Settings, ChatBackend, Local};

/// 一条连接此刻的样子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// 没有密钥 / 没装（或找不到配套的 kb-mcp）。
    #[default]
    Missing,
    /// 装了但没登录。
    NoLogin,
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conns {
    /// 设置里选的那条。
    pub chosen: ChatBackend,
    /// 按 `ChatBackend::ALL` 的顺序。
    states: [State; 3],
}

/// 两个本机 CLI 各自登没登录（Claude Code、Codex 的顺序）。None = 还没查过，当作没登录（不确定就不用）。
pub type Logins = Option<[bool; 2]>;

/// 问两个 CLI"登录了吗"：各起一个小进程，并排跑。每个要三四秒（CLI 自己起得慢），所以只在后台线程上调，
/// 结果交回命令线程再 `Conns::now`。没装的直接算"否"。
pub fn logins(settings: &Settings) -> [bool; 2] {
    let one = |l: Local| l.find(&l.settings(settings).command).is_some_and(|exe| l.logged_in(&exe, settings));
    std::thread::scope(|s| {
        let codex = s.spawn(|| one(Local::Codex));
        [one(Local::ClaudeCode), codex.join().unwrap_or(false)]
    })
}

impl Conns {
    /// 此刻的样子：密钥看有没有、CLI 看找不找得到（只看文件，很快），登没登录用上次后台查到的 `logins`。
    pub fn now(settings: &Settings, has_key: bool, logins: Logins) -> Conns {
        // 本机两条路的工具都靠和本程序放在一起的 kb-mcp：没有它就都用不了。
        let mcp = std::env::current_exe().ok().is_some_and(|e| e.with_file_name("kb-mcp.exe").is_file());
        let local = |l: Local, i: usize| match l.find(&l.settings(settings).command) {
            Some(_) if mcp => if logins.is_some_and(|ok| ok[i]) { State::Ready } else { State::NoLogin },
            _ => State::Missing,
        };
        let key = if has_key { State::Ready } else { State::Missing };
        Conns { chosen: settings.ai.chat_backend, states: [key, local(Local::ClaudeCode, 0), local(Local::Codex, 1)] }
    }

    /// 截图、测试用：直接给出三条的样子。
    pub fn new(chosen: ChatBackend, states: [State; 3]) -> Conns {
        Conns { chosen, states }
    }

    pub fn state(&self, b: ChatBackend) -> State {
        ChatBackend::ALL.iter().position(|x| *x == b).map_or(State::Missing, |i| self.states[i])
    }

    /// 该用哪一条：只有选的那条，且能用；否则 None（绝不退到别的连接）。
    pub fn using(&self) -> Option<ChatBackend> {
        (self.state(self.chosen) == State::Ready).then_some(self.chosen)
    }

    /// 选的那条缺了什么（能用就是 None）：说法和聊天出错时同一套。
    pub fn problem(&self) -> Option<Status> {
        match (self.chosen.local(), self.state(self.chosen)) {
            (_, State::Ready) => None,
            (None, _) => Some(Status::NoKey),
            (Some(l), State::NoLogin) => Some(Status::CliLogin(l)),
            (Some(l), State::Missing) => Some(Status::NoCli(l)),
        }
    }
}

/// 这条本机 CLI 的官方安装页（设置页"去安装"）。
pub fn install_url(settings: &Settings, l: Local) -> &str {
    &l.settings(settings).install
}


#[cfg(test)]
mod tests {
    use super::*;

    /// 隐私：只用选的那条；选的用不了时，别的就算能用也不退过去。
    #[test]
    fn only_the_chosen_connection_is_used() {
        let c = Conns::new(ChatBackend::Api, [State::Missing, State::Ready, State::Ready]);
        assert_eq!(c.using(), None);
        let c = Conns::new(ChatBackend::Codex, [State::Missing, State::NoLogin, State::Ready]);
        assert_eq!(c.using(), Some(ChatBackend::Codex));
    }
}
