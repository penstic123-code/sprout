//! AI 接在命令线程上（ops.rs 调用）：读设置、取密钥、造模型接入和会话循环；读最近的会话；
//! 发一句话（需要时先建会话）；存密钥、换模型后按新设置重建。都会碰磁盘或凭据管理器，所以不在界面线程。
//! 没有密钥时用假模型（不联网），界面角上显示一个安静的标记，不弹窗。

use std::{path::PathBuf, sync::Arc};

use kb_ai::{Chat, ChatBackend, ModelProvider, Settings, Task, TurnHandle, providers, secret};

use crate::settings::Settings as AppSettings;
use kb_command::Engine;
use kb_domain::{Id, Message, Session};
use kb_scene::ui::Proposed;

/// 界面要知道的 AI 状态（设置面板、角上的标记）。
#[derive(Clone, Debug, Default)]
pub struct AiInfo {
    /// 聊天模型。
    pub model: String,
    /// 例行活模型（整理第一步、压缩、要点）。
    pub routine: String,
    pub choices: Vec<String>,
    /// 模型 ID → 界面上的名字（`label`）。
    pub labels: std::collections::BTreeMap<String, String>,
    /// 用的是假模型（没有密钥，或设置里写了 fake）。
    pub fake: bool,
    /// 聊天走哪条路。
    pub backend: ChatBackend,
    /// 存着的密钥的末四位；界面只显示这个。
    pub key_tail: Option<String>,
    /// 设置读不了、模型造不出来时的原因。
    pub error: Option<String>,
    /// 每日整理的时刻 "HH:MM"，空 = 关。
    pub organize: String,
    /// 设置页能选的整理时刻（`[organize] times`）。
    pub times: Vec<String>,
}

impl AiInfo {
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

/// 按设置和密钥造这种任务用的模型。没有密钥时 claude 换成假模型（不联网，只演不改库）。
/// 会真的转正草稿、合并卡的 fake-organize 只给 `--fake` 和测试，这里绝不造：定时整理没有密钥就不跑（organize_timer.rs）。
/// 返回（模型, 是不是假的）。
pub fn make_provider(settings: &Settings, has_key: bool, task: Task) -> Result<(Arc<dyn ModelProvider>, bool), String> {
    let fake = settings.ai.provider == "claude" && !has_key;
    let name = if fake { "fake" } else { settings.ai.provider.as_str() };
    let provider = providers::make(name, settings, task).ok_or_else(|| format!("没有这个模型接入：{name}"))?;
    Ok((Arc::from(provider), fake || name.starts_with("fake")))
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
}

/// 新会话的标题取第一句话的前这么多个字。
const TITLE_CHARS: usize = 20;

impl Ai {
    pub fn new(engine: Arc<Engine>, vault: PathBuf, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let settings = Arc::new(AppSettings::load(None).expect("默认设置"));
        let mut ai = Self { engine, wake, vault, settings, unread: None, chat: None, info: Arc::default() };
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
        let key = secret::get().unwrap_or_else(|e| {
            eprintln!("读不了凭据管理器：{e}");
            None
        });
        let key_tail = key.as_deref().map(|k| k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect());
        let built = self.reload().and_then(|s| {
            let backend = s.ai.ai.chat_backend;
            let (chat, fake) = match backend {
                ChatBackend::Api => {
                    let (provider, fake) = make_provider(&s.ai, key.is_some(), Task::Chat)?;
                    let (compactor, _) = make_provider(&s.ai, key.is_some(), Task::Routine)?;
                    (Chat::new(self.engine.clone(), provider, compactor, &s.ai)?, fake)
                }
                ChatBackend::ClaudeCode => (Chat::claude_code(self.engine.clone(), &self.vault, &s.ai)?, false),
            };
            let c = &s.ai.claude;
            Ok((chat, fake, backend, c.task.chat.model.clone(), c.task.routine.model.clone(), c.conn.choices.clone(), c.conn.labels.clone(), s.ai.organize.time.clone(), s.ai.organize.times.clone()))
        });
        self.info = Arc::new(match built {
            Ok((chat, fake, backend, model, routine, choices, labels, organize, times)) => {
                self.chat = Some(Arc::new(chat));
                AiInfo { model, routine, choices, labels, fake, backend, key_tail, error: None, organize, times }
            }
            Err(e) => {
                self.chat = None;
                AiInfo { key_tail, error: Some(e), ..AiInfo::default() }
            }
        });
    }

    /// 所有会话，从旧到新。
    pub fn sessions(&self) -> Vec<Session> {
        self.engine.store().sessions().inspect_err(|e| eprintln!("读不了会话：{e}")).unwrap_or_default()
    }

    /// 指定的会话（None = 最近一个）和它的消息；找不到时都是空的。
    pub fn open(&self, id: Option<Id>) -> (Option<Session>, Vec<Message>) {
        let session = self.sessions().into_iter().rev().find(|s| id.is_none_or(|i| s.id == i));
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

    pub fn say(&mut self, session: Option<Id>, canvas: Option<Id>, text: String, picks: kb_ai::Picks) -> Result<(Session, TurnHandle), String> {
        let chat = self.chat.clone().ok_or_else(|| self.info.error.clone().unwrap_or_default())?;
        let session = match session {
            Some(id) => Session { id, title: String::new() },
            None => {
                let title: String = text.trim().chars().take(TITLE_CHARS).collect();
                Session { id: chat.new_session(&title)?, title }
            }
        };
        let turn = chat.start(session.id, canvas, text, picks, self.wake.clone());
        Ok((session, turn))
    }

    pub fn set_key(&mut self, key: Option<&str>) -> Arc<AiInfo> {
        let done = match key {
            Some(k) => secret::set(k),
            None => secret::clear(),
        };
        if let Err(e) = done {
            eprintln!("凭据管理器写不进去：{e}");
        }
        self.rebuild();
        self.info()
    }

    /// 换聊天走哪条路；下一句话起生效。
    pub fn set_backend(&mut self, backend: ChatBackend) -> Arc<AiInfo> {
        if let Err(e) = Settings::save_backend(&self.vault, backend) {
            eprintln!("存不了聊天接法：{e}");
        }
        self.rebuild();
        self.info()
    }

    /// 写某种任务的模型（界面只给 chat 和 routine）；写完整个重建，新模型下一句话起生效。
    pub fn set_model(&mut self, task: Task, model: &str) -> Arc<AiInfo> {
        if let Err(e) = Settings::save_model(&self.vault, task, model) {
            eprintln!("存不了模型设置：{e}");
        }
        self.rebuild();
        self.info()
    }
}
