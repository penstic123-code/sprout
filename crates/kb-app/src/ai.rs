//! AI 接在命令线程上（ops.rs 调用）：读设置、取密钥、造模型接入和会话循环；读最近的会话；
//! 发一句话（需要时先建会话）；存密钥、换模型后按新设置重建。都会碰磁盘或凭据管理器，所以不在界面线程。
//! 没有密钥时用假模型（不联网），界面角上显示一个安静的标记，不弹窗。

use std::{path::PathBuf, sync::Arc};

use kb_ai::{Chat, Settings, TurnHandle, providers, secret};
use kb_command::Engine;
use kb_domain::{Id, Message, Session};

/// 界面要知道的 AI 状态（设置面板、角上的标记）。
#[derive(Clone, Debug, Default)]
pub struct AiInfo {
    pub model: String,
    pub choices: Vec<String>,
    /// 用的是假模型（没有密钥，或设置里写了 fake）。
    pub fake: bool,
    /// 存着的密钥的末四位；界面只显示这个。
    pub key_tail: Option<String>,
    /// 设置读不了、模型造不出来时的原因。
    pub error: Option<String>,
}

pub struct Ai {
    engine: Arc<Engine>,
    /// 一轮里每来一个事件就叫醒界面。
    wake: Arc<dyn Fn() + Send + Sync>,
    vault: PathBuf,
    chat: Option<Arc<Chat>>,
    info: AiInfo,
}

/// 新会话的标题取第一句话的前这么多个字。
const TITLE_CHARS: usize = 20;

impl Ai {
    pub fn new(engine: Arc<Engine>, vault: PathBuf, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let mut ai = Self { engine, wake, vault, chat: None, info: AiInfo::default() };
        ai.rebuild();
        ai
    }

    pub fn info(&self) -> AiInfo {
        self.info.clone()
    }

    /// 按此刻的设置和密钥重建；出错时 chat 为 None，原因记在 info.error。
    fn rebuild(&mut self) {
        let key = secret::get().unwrap_or_else(|e| {
            eprintln!("读不了凭据管理器：{e}");
            None
        });
        let key_tail = key.as_deref().map(|k| k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect());
        let built = Settings::load(Some(&self.vault)).and_then(|s| {
            // 设置要 claude 但没有密钥：用假模型，界面上标出来。
            let name = if s.ai.provider == "claude" && key.is_none() { "fake" } else { s.ai.provider.as_str() };
            let provider = providers::make(name, &s).ok_or_else(|| format!("没有这个模型接入：{name}"))?;
            let chat = Chat::new(self.engine.clone(), Arc::from(provider), &s)?;
            Ok((chat, name == "fake", s.claude.model.clone(), s.claude.choices.clone()))
        });
        self.info = match built {
            Ok((chat, fake, model, choices)) => {
                self.chat = Some(Arc::new(chat));
                AiInfo { model, choices, fake, key_tail, error: None }
            }
            Err(e) => {
                self.chat = None;
                AiInfo { key_tail, error: Some(e), ..AiInfo::default() }
            }
        };
    }

    /// 最近一个会话和它的消息；还没有会话时都是空的。
    pub fn latest(&self) -> (Option<Session>, Vec<Message>) {
        let store = self.engine.store();
        let session = store.sessions().inspect_err(|e| eprintln!("读不了会话：{e}")).ok().and_then(|s| s.into_iter().last());
        let messages = session.as_ref().and_then(|s| store.messages(s.id).inspect_err(|e| eprintln!("读不了消息：{e}")).ok()).unwrap_or_default();
        (session, messages)
    }

    pub fn say(&mut self, session: Option<Id>, canvas: Option<Id>, text: String) -> Result<(Session, TurnHandle), String> {
        let chat = self.chat.clone().ok_or_else(|| self.info.error.clone().unwrap_or_default())?;
        let session = match session {
            Some(id) => Session { id, title: String::new() },
            None => {
                let title: String = text.trim().chars().take(TITLE_CHARS).collect();
                Session { id: chat.new_session(&title)?, title }
            }
        };
        let turn = chat.start(session.id, canvas, text, self.wake.clone());
        Ok((session, turn))
    }

    pub fn set_key(&mut self, key: Option<&str>) -> AiInfo {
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

    pub fn set_model(&mut self, model: &str) -> AiInfo {
        if let Err(e) = Settings::save_model(&self.vault, model) {
            eprintln!("存不了模型设置：{e}");
        }
        self.rebuild();
        self.info()
    }
}
