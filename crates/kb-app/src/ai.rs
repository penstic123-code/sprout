//! AI 接在命令线程上（ops.rs 调用）：读设置、取密钥、造模型接入和会话循环；读最近的会话；
//! 发一句话（需要时先建会话）；存密钥、换模型后按新设置重建。都会碰磁盘或凭据管理器，所以不在界面线程。
//! 只用设置里选的那条连接：它用不了（没密钥、没装、没登录、还在检查）就不造聊天，发话时说缺了什么，绝不退到别的连接，也没有假模型。

use std::{path::PathBuf, sync::Arc};

use kb_ai::{Chat, ChatBackend, Conns, Logins, Settings, Task, TurnHandle, providers, secret};

use crate::settings::Settings as AppSettings;
use kb_command::Engine;
use kb_domain::{Id, Message, Session};
use kb_scene::ui::Proposed;

/// 界面要知道的 AI 状态（设置面板、角上的标记）。
#[derive(Clone, Debug, Default)]
pub struct AiInfo {
    /// 选中那条连接的聊天模型、能选的模型和它们的名字（模型 ID → 界面上的名字，`label`）：密钥和 Claude Code 是 `[model.claude]` 的，Codex 是 `[ai.codex]` 的，Gemini / DeepSeek 是 `[model.compat.*]` 的。
    pub model: String,
    pub choices: Vec<String>,
    pub labels: std::collections::BTreeMap<String, String>,
    /// 例行活模型（整理第一步、压缩、要点）；None = 这条连接整理和聊天共用一个模型（Codex），页上不单列。
    pub routine: Option<String>,
    /// 聊天的强度、能选的强度和它们的名字（`[ai.effort]`）；Gemini / DeepSeek 没有强度，两个都是空。
    pub effort: String,
    pub efforts: Vec<String>,
    pub effort_labels: std::collections::BTreeMap<String, String>,
    /// 五条连接（Claude 密钥、本机 Claude Code、本机 Codex、Gemini 密钥、DeepSeek 密钥）此刻的样子和设置里选的那条；聊天、整理都按它的 `using` 走。
    pub conns: Conns,
    /// 三个本机 CLI 的官方安装页（Claude Code、Codex、Gemini CLI 的顺序），设置页"去安装"打开。
    pub install: [String; kb_ai::Local::COUNT],
    /// 三个本机 CLI"去登录"在终端里跑的整条命令（同样的顺序）。
    pub sign_in: [Vec<String>; kb_ai::Local::COUNT],
    /// 选中那条连接存着的密钥的末四位（本机 CLI 没有）；界面只显示这个。
    pub key_tail: Option<String>,
    /// 设置读不了、模型造不出来时的原因。
    pub error: Option<String>,
    /// 每日整理的时刻 "HH:MM"，空 = 关。
    pub organize: String,
    /// 设置页能选的整理时刻（`[organize] times`）。
    pub times: Vec<String>,
}

impl AiInfo {
    /// 按设置和五条连接此刻的样子填全（密钥末四位、错误另填）：设置页、聊天栏、截图都从这一处来。
    pub fn of(s: &kb_ai::Settings, conns: Conns) -> AiInfo {
        let (claude, codex, gemini_cli) = (&s.claude, &s.ai.codex, &s.ai.gemini_cli);
        let (model, choices, labels, routine, effort, efforts) = match conns.chosen {
            ChatBackend::Codex => (codex.model.clone(), codex.choices.clone(), codex.labels.clone(), None, codex.effort.clone(), s.ai.effort.choices.clone()),
            ChatBackend::GeminiCli => (gemini_cli.model.clone(), gemini_cli.choices.clone(), gemini_cli.labels.clone(), None, String::new(), Vec::new()),
            ChatBackend::DeepSeek | ChatBackend::Gemini => {
                let p = &s.compat[conns.chosen.name()];
                (p.model(Task::Chat).into(), p.choices.clone(), p.labels.clone(), Some(p.model(Task::Routine).into()), String::new(), Vec::new())
            }
            ChatBackend::Api | ChatBackend::ClaudeCode => {
                let conn = &claude.conn;
                (conn.family(&claude.task.chat.model), conn.choices.clone(), conn.labels.clone(), Some(conn.family(&claude.task.routine.model)), claude.task.chat.effort.clone(), s.ai.effort.choices.clone())
            }
        };
        let locals = kb_ai::Local::ALL;
        AiInfo {
            model,
            choices,
            labels,
            routine,
            effort,
            efforts,
            effort_labels: s.ai.effort.labels.clone(),
            conns,
            install: locals.map(|l| kb_ai::install_url(s, l).to_string()),
            sign_in: locals.map(|l| kb_ai::sign_in_command(s, l)),
            organize: s.organize.time.clone(),
            times: s.organize.times.clone(),
            ..AiInfo::default()
        }
    }

    /// 模型在界面上叫什么：有名字用名字，没有才显示 ID。
    pub fn label<'a>(&'a self, model: &'a str) -> &'a str {
        self.labels.get(model).map_or(model, String::as_str)
    }
}

/// 设置面板里整理时间的选项（开关管开关，这里没有"关闭"）；设置文件里手写了别的时刻就把它也放进去。
pub fn organize_choices(times: &[String], current: &str) -> Vec<String> {
    let mut v = times.to_vec();
    if !current.is_empty() && !v.iter().any(|t| t == current) {
        v.push(current.to_string());
    }
    v
}

/// 发话时选的连接用不了：缺了什么（一句话，带"去设置"，ops 回 `Reply::NoModel`），或别的发不出去的原因。
pub enum SayError {
    NoModel(String),
    Failed(String),
}

pub struct Ai {
    engine: Arc<Engine>,
    /// 一轮里每来一个事件就叫醒界面。
    wake: Arc<dyn Fn() + Send + Sync>,
    vault: PathBuf,
    /// 命令线程唯一的一份设置（`settings()` / `reload()`）：启动时是默认值，读盘成功后换成库里那份。
    settings: Arc<AppSettings>,
    /// 最近一次读盘失败的原因：这时手里那份不是库里的设置，不能拿去整理（`organize_settings` 返回 None）。
    unread: Option<String>,
    chat: Option<Arc<Chat>>,
    info: Arc<AiInfo>,
    /// 两个本机 CLI 的状态：后台查（`check_logins`，一次三四秒）；没回来是 None = 检查中，不当作能用。
    logins: Logins,
    /// 本机管道（kb-bridge）开成了没有：没开成，本机 CLI 的知识库工具接不回来（`set_piped`）。
    piped: bool,
    /// 聊天栏开着的会话：常驻的本机 CLI 按它预热（`warm`）。
    shown: Option<Id>,
}

/// 新会话的标题取第一句话的前这么多个字。
const TITLE_CHARS: usize = 20;

impl Ai {
    pub fn new(engine: Arc<Engine>, vault: PathBuf, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let settings = Arc::new(AppSettings::load(None).expect("默认设置"));
        let mut ai = Self { engine, wake, vault, settings, unread: None, chat: None, info: Arc::default(), logins: None, piped: true, shown: None };
        ai.rebuild();
        ai
    }

    pub fn info(&self) -> Arc<AiInfo> {
        self.info.clone()
    }

    /// 此刻的设置（命令线程唯一的一份）：定时器直接用，界面经 `Reply::Opened` 拿到同一个 `Arc`。
    pub fn settings(&self) -> Arc<AppSettings> {
        self.settings.clone()
    }

    /// 整理用的设置：最近一次读盘失败时是 None（不拿启动时的默认值悄悄整理），原因已在 `info().error` 里给界面。
    pub fn organize_settings(&self) -> Option<Arc<AppSettings>> {
        self.unread.is_none().then(|| self.settings.clone())
    }

    /// 从盘上重读设置，成功就换掉手里这份；失败记下原因（整理停下，见 `organize_settings`）。
    /// 设置只在启动和我们自己写完之后读，别处都用 `settings()`。
    fn reload(&mut self) -> Result<Arc<AppSettings>, String> {
        let read = AppSettings::load(Some(&self.vault)).map(Arc::new);
        self.unread = read.as_ref().err().cloned();
        let s = read?;
        self.settings = s.clone();
        Ok(s)
    }

    /// 按此刻的设置和密钥重建；出错时 chat 为 None，原因记在 info.error。
    fn rebuild(&mut self) {
        // 每条走密钥的连接各一个密钥；按 ChatBackend::ALL 的顺序，本机 CLI 的位置是 None。
        let keys = ChatBackend::ALL.map(|b| {
            b.account().and_then(|a| {
                secret::get(a).unwrap_or_else(|e| {
                    eprintln!("读不了凭据管理器：{e}");
                    None
                })
            })
        });
        let tail = |chosen: ChatBackend| {
            let at = ChatBackend::ALL.iter().position(|b| *b == chosen)?;
            keys[at].as_deref().map(|k| k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>())
        };
        let (logins, piped) = (self.logins, self.piped);
        let built = self.reload().and_then(|s| {
            // 只用选的那条（kb_ai::Conns）：走密钥的用它的密钥，本机 CLI 用它自己的登录；它用不了（含还在检查）就不造聊天，
            // 发话时说缺了什么。不退到别的连接，也不造假模型。
            let chosen = s.ai.ai.chat_backend;
            let conns = Conns::now(chosen, keys.each_ref().map(Option::is_some), logins, piped);
            let chat = match conns.using() {
                Some(b) => match (b.remote(), b.local()) {
                    (Some(name), _) => {
                        let make = |task| providers::make(name, &s.ai, task).map(Arc::from).ok_or_else(|| format!("没有这个模型：{name}"));
                        Some(Chat::new(self.engine.clone(), make(Task::Chat)?, make(Task::Routine)?, &s.ai)?)
                    }
                    (None, kind) => kind.map(|kind| Chat::local(kind, self.engine.clone(), &self.vault, &s.ai)).transpose()?,
                },
                None => None,
            };
            let info = AiInfo { key_tail: tail(chosen), ..AiInfo::of(&s.ai, conns) };
            Ok((chat, info))
        });
        self.info = Arc::new(match built {
            Ok((chat, info)) => {
                self.chat = chat.map(Arc::new);
                info
            }
            Err(e) => {
                self.chat = None;
                AiInfo { error: Some(e), ..AiInfo::default() }
            }
        });
        self.warm();
    }

    /// 走本机 CLI 时把聊天的常驻进程先起好（接着聊天栏开着的会话），第一句话不用等 CLI 起来：打开会话和重建聊天之后各一次。
    /// 在后台线程起，不卡命令线程；重建时旧聊天连同它的常驻进程一起丢掉。
    fn warm(&self) {
        if let (Some(chat), Some(id)) = (self.chat.clone(), self.shown) {
            std::thread::spawn(move || {
                if let Err(e) = chat.warm(id) {
                    eprintln!("预热本机 CLI 失败：{e}");
                }
            });
        }
    }

    /// 在后台问三个本机 CLI 登没登录（一次三四秒，不能卡命令线程）；查完 `done` 在那条线程上调，命令线程收到后 `set_logins`。
    pub fn check_logins(&self, done: impl FnOnce([kb_ai::State; kb_ai::Local::COUNT]) + Send + 'static) {
        let settings = self.settings.clone();
        std::thread::spawn(move || done(kb_ai::logins(&settings.ai)));
    }

    /// 后台查到的登录情况：变了才重建（聊天可能要换一条连接）；返回给界面的新状态，没变是 None。
    pub fn set_logins(&mut self, logins: [kb_ai::State; kb_ai::Local::COUNT]) -> Option<Arc<AiInfo>> {
        if self.logins == Some(logins) {
            return None;
        }
        self.logins = Some(logins);
        self.rebuild();
        Some(self.info())
    }

    /// 本机管道没开成（启动时 kb-bridge 起不来）：本机 CLI 那两条都用不了，重建后 `info().conns` 里是问题。
    pub fn set_piped(&mut self, piped: bool) -> Arc<AiInfo> {
        self.piped = piped;
        self.rebuild();
        self.info()
    }

    /// 所有会话，从旧到新。
    pub fn sessions(&self) -> Vec<Session> {
        self.engine.store().sessions().inspect_err(|e| eprintln!("读不了会话：{e}")).unwrap_or_default()
    }

    /// 指定的会话（None = 最近一个）和它的消息；找不到时都是空的。
    pub fn open(&mut self, id: Option<Id>) -> (Option<Session>, Vec<Message>) {
        let session = self.sessions().into_iter().rev().find(|s| id.is_none_or(|i| s.id == i));
        self.shown = session.as_ref().map(|s| s.id);
        self.warm();
        let messages = session.as_ref().and_then(|s| self.engine.store().messages(s.id).inspect_err(|e| eprintln!("读不了消息：{e}")).ok()).unwrap_or_default();
        (session, messages)
    }

    /// 这些消息里整理结果小卡（`Block::Organized`）已经整轮撤掉的：它的操作在操作日志里都不再是 Done（撤销记在库里，重开也在）。
    pub fn undone(&self, messages: &[Message]) -> Vec<Id> {
        let store = self.engine.store();
        let live = |op: &String| store.op(op).ok().flatten().is_some_and(|r| r.status == kb_domain::OpStatus::Done);
        let round = |m: &&Message| m.blocks.iter().any(|b| matches!(b, kb_domain::Block::Organized { ops, .. } if !ops.iter().any(live)));
        messages.iter().filter(round).map(|m| m.id).collect()
    }

    /// 整理会话里还没点的提议（读法在 kb_ai::waiting，状态以库为准）：白板和聊天栏共用这一份。
    pub fn proposals(&self) -> Vec<Proposed> {
        kb_ai::waiting(&self.engine).into_iter().map(|w| Proposed { key: (w.message, w.index), members: w.circle, label: w.label, tool: w.tool }).collect()
    }

    /// 整理时间写进知识库的 settings.toml 后重读；定时器用的就是这份，不用重建聊天。
    pub fn set_organize(&mut self, time: &str) -> Arc<AiInfo> {
        if let Err(e) = Settings::save_organize(&self.vault, time) {
            eprintln!("存不了整理时间：{e}");
        }
        match self.reload() {
            Ok(s) if self.chat.is_some() => Arc::make_mut(&mut self.info).organize = s.ai.organize.time.clone(),
            // 之前没建起来（比如设置读不了）：这次读到了就整个重建，界面上的报错跟着消失。
            Ok(_) => self.rebuild(),
            Err(e) => Arc::make_mut(&mut self.info).error = Some(e),
        }
        self.info()
    }

    /// 设置页的一项写进知识库的 settings.toml 后重读；字体、桌面、画笔不碰 AI，不用重建聊天。读不了时手里那份不变。
    pub fn set_look(&mut self, path: &[&str], value: toml::Value) -> Arc<AppSettings> {
        if let Err(e) = kb_settings::set(&self.vault, path, value) {
            eprintln!("存不了设置 {}：{e}", path.join("."));
        }
        if let Err(e) = self.reload() {
            Arc::make_mut(&mut self.info).error = Some(e);
        }
        self.settings()
    }

    pub fn say(&mut self, session: Option<Id>, text: String, picks: kb_ai::Picks) -> Result<(Session, TurnHandle), SayError> {
        // 没造出聊天：设置读不了（原因在 error），或选的连接用不了（说缺了什么）。不换别的连接代发。
        let Some(chat) = self.chat.clone() else {
            return Err(match &self.info.error {
                Some(e) => SayError::Failed(e.clone()),
                None => SayError::NoModel(self.info.conns.problem().map_or_else(String::new, |p| p.to_string())),
            });
        };
        let session = match session {
            Some(id) => Session { id, title: String::new() },
            None => {
                let title: String = text.trim().chars().take(TITLE_CHARS).collect();
                Session { id: chat.new_session(&title).map_err(SayError::Failed)?, title }
            }
        };
        let turn = chat.start(session.id, text, picks, self.wake.clone());
        Ok((session, turn))
    }

    /// 存（或删）选中那条连接的密钥；本机 CLI 没有密钥，界面不会发这个。
    pub fn set_key(&mut self, key: Option<&str>) -> Arc<AiInfo> {
        let done = self.settings.ai.ai.chat_backend.account().ok_or_else(|| "这条连接没有密钥".to_string()).and_then(|a| match key {
            Some(k) => secret::set(a, k),
            None => secret::clear(a),
        });
        if let Err(e) = done {
            eprintln!("凭据管理器写不进去：{e}");
        }
        self.rebuild();
        self.info()
    }

    /// 换 AI 走哪条连接（聊天和整理共用）；下一句话起生效。
    pub fn set_backend(&mut self, backend: ChatBackend) -> Arc<AiInfo> {
        if let Err(e) = Settings::save_backend(&self.vault, backend) {
            eprintln!("存不了 AI 连接：{e}");
        }
        self.rebuild();
        self.info()
    }

    /// 写选中那条连接某种任务的模型（界面只给 chat 和 routine）；写完整个重建，新模型下一句话起生效。
    pub fn set_model(&mut self, task: Task, model: &str) -> Arc<AiInfo> {
        let backend = self.settings.ai.ai.chat_backend;
        self.save(Settings::save_model(&self.vault, backend, task, model))
    }

    /// 写选中那条连接聊天的强度。
    pub fn set_effort(&mut self, effort: &str) -> Arc<AiInfo> {
        let backend = self.settings.ai.ai.chat_backend;
        self.save(Settings::save_effort(&self.vault, backend, effort))
    }

    fn save(&mut self, saved: Result<(), String>) -> Arc<AiInfo> {
        if let Err(e) = saved {
            eprintln!("存不了模型设置：{e}");
        }
        self.rebuild();
        self.info()
    }
}
