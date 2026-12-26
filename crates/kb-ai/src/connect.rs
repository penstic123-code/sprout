//! AI 连接（design/chat-ai.md「连接」）：五条路（Claude 密钥、本机 Claude Code、本机 Codex、Gemini 密钥、DeepSeek 密钥）各自现在能不能用，和该用哪一条。
//! 选择只有一个（settings.toml `[ai] chat_backend`），聊天和每日整理都按这里的 `using` 走：只用选的那条，能用才用；
//! 不退到别的连接（用户没选的连接不该收到库里的内容）。用不了就是 None：聊天不发、不整理（没有假模型兜底）；`problem` 说选的那条缺了什么（全局状态条、设置页用）。
//! 检测只在本机：密钥（Claude、Gemini、DeepSeek 各一个）看凭据管理器里有没有；CLI 看找不找得到、配套的 kb-mcp 在不在、它自己说登没登录（不联网、不花额度；找程序和问登录都可能慢，全在后台查，见 `logins`，`Conns::now` 只读它的结果）。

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
    /// 本机 CLI 的后台检查还没回来：不当作能用，也不说没登录。
    Checking,
    /// 本程序没能开本机管道（kb-bridge），CLI 的知识库工具接不回来。
    NoPipe,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conns {
    /// 设置里选的那条。
    pub chosen: ChatBackend,
    /// 按 `ChatBackend::ALL` 的顺序。
    states: [State; ChatBackend::COUNT],
}

/// 三个本机 CLI（Claude Code、Codex、Gemini CLI 的顺序）各自的状态。None = 后台还没查回来（`State::Checking`，不确定就不用）。
pub type Logins = Option<[State; Local::COUNT]>;

/// 问三个 CLI：找得到吗、配套的 kb-mcp 在不在、自己说登录了没有：各起一个小进程，并排跑。
/// 每个要三四秒（CLI 自己起得慢，macOS 上找程序还要问登录 shell 的 PATH），所以只在后台线程上调，
/// 结果交回命令线程再 `Conns::now`，命令线程从不等它。
pub fn logins(settings: &Settings) -> [State; Local::COUNT] {
    // 本机几条路的工具都靠和本程序放在一起的 kb-mcp：没有它就都用不了。
    let mcp = std::env::current_exe().ok().is_some_and(|e| crate::local::mcp_beside(&e).is_file());
    let one = |l: Local| match l.find(&l.settings(settings).command) {
        Some(exe) if mcp => if l.logged_in(&exe, settings) { State::Ready } else { State::NoLogin },
        _ => State::Missing,
    };
    std::thread::scope(|s| {
        let codex = s.spawn(|| one(Local::Codex));
        let gemini = s.spawn(|| one(Local::Gemini));
        [one(Local::ClaudeCode), codex.join().unwrap_or(State::Missing), gemini.join().unwrap_or(State::Missing)]
    })
}

impl Conns {
    /// 此刻的样子：密钥看有没有（`has_key` 按 `ChatBackend::ALL` 的顺序，本机 CLI 的位置不看），CLI 只读后台查到的 `logins`（没回来 = 检查中）；
    /// `piped` = 本机管道开成了没有（没开成，CLI 都用不了）。
    pub fn now(chosen: ChatBackend, has_key: [bool; ChatBackend::COUNT], logins: Logins, piped: bool) -> Conns {
        let local = |l: Local| match logins {
            None => State::Checking,
            Some(_) if !piped => State::NoPipe,
            Some(found) => found[l as usize],
        };
        let states = std::array::from_fn(|i| {
            let b = ChatBackend::ALL[i];
            match b.local() {
                Some(l) => local(l),
                None if has_key[i] => State::Ready,
                None => State::Missing,
            }
        });
        Conns { chosen, states }
    }

    /// 截图、测试用：直接给出各条的样子。
    pub fn new(chosen: ChatBackend, states: [State; ChatBackend::COUNT]) -> Conns {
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
            (_, State::Checking) => Some(Status::Checking),
            (_, State::NoPipe) => Some(Status::Failed("本机管道没开".into())),
            (None, _) => Some(Status::NoKey),
            (Some(l), State::NoLogin) => Some(Status::CliLogin(l)),
            (Some(l), State::Missing) => Some(Status::NoCli(l)),
        }
    }
}

/// 设置页"去登录"在终端里跑的整条命令（程序 + 子命令）：设置里写了路径用它，没写就是程序名（终端按自己的 PATH 找）。
pub fn sign_in_command(settings: &Settings, l: Local) -> Vec<String> {
    let s = l.settings(settings);
    let program = if s.command.is_empty() { l.program().to_string() } else { s.command.clone() };
    std::iter::once(program).chain(s.sign_in.iter().cloned()).collect()
}

/// 这条本机 CLI 的官方安装页（设置页"去安装"）。
pub fn install_url(settings: &Settings, l: Local) -> &str {
    &l.settings(settings).install
}


#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [bool; ChatBackend::COUNT] = [true; ChatBackend::COUNT];

    /// 隐私：只用选的那条；选的用不了时，别的就算能用也不退过去。
    #[test]
    fn only_the_chosen_connection_is_used() {
        let c = Conns::new(ChatBackend::Api, [State::Missing, State::Ready, State::Ready, State::Ready, State::Ready, State::Missing]);
        assert_eq!(c.using(), None);
        let c = Conns::new(ChatBackend::Codex, [State::Missing, State::NoLogin, State::Ready, State::Missing, State::Missing, State::Missing]);
        assert_eq!(c.using(), Some(ChatBackend::Codex));
        let c = Conns::new(ChatBackend::GeminiCli, [State::Missing, State::NoLogin, State::NoLogin, State::Ready, State::Missing, State::Missing]);
        assert_eq!(c.using(), Some(ChatBackend::GeminiCli));
        let c = Conns::new(ChatBackend::Gemini, [State::Ready, State::Ready, State::Ready, State::Ready, State::Missing, State::Ready]);
        assert_eq!(c.using(), None);
    }

    /// 隐私：后台检查没回来时本机 CLI 是"检查中"，不是能用也不是没登录；选的是密钥那条则不受影响。
    #[test]
    fn checking_is_neither_ready_nor_logged_out() {
        let c = Conns::now(ChatBackend::ClaudeCode, KEYS, None, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::Checking)));
        let c = Conns::now(ChatBackend::Api, KEYS, None, true);
        assert_eq!(c.using(), Some(ChatBackend::Api));
        let c = Conns::now(ChatBackend::Codex, [false; ChatBackend::COUNT], Some([State::Ready; Local::COUNT]), false);
        assert_eq!(c.using(), None);
        // 几条密钥各用各的：Claude、Gemini、DeepSeek 互不借用。
        let only_claude = [true, false, false, false, false, false];
        let only_gemini = [false, false, false, false, true, false];
        let only_deepseek = [false, false, false, false, false, true];
        let ready = Some([State::Ready; Local::COUNT]);

        let c = Conns::now(ChatBackend::Gemini, only_claude, ready, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::NoKey)));
        let c = Conns::now(ChatBackend::DeepSeek, only_claude, ready, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::NoKey)));
        let c = Conns::now(ChatBackend::DeepSeek, only_gemini, ready, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::NoKey)));
        let c = Conns::now(ChatBackend::Gemini, only_deepseek, ready, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::NoKey)));
        let c = Conns::now(ChatBackend::Api, only_gemini, ready, true);
        assert_eq!((c.using(), c.problem()), (None, Some(Status::NoKey)));
        let c = Conns::now(ChatBackend::Gemini, only_gemini, ready, true);
        assert_eq!((c.using(), c.problem()), (Some(ChatBackend::Gemini), None));
    }
}
