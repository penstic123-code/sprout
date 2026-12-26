//! 软件里一轮对话借给外部进程的写入身份（本机 CLI（Claude Code / Codex）经 kb-mcp 写库，design/chat-ai.md「本机 CLI」）。
//! 为什么由主人发放：管道那头只报得出一个令牌，身份、会话、禁用名单、次数上限全在这里，那头说自己是谁都不算；
//! 这一轮一结束（或取消）凭据就作废，迟到的 kb-mcp 再写也进不来。
//! 令牌跟着 kb-mcp 进程走（起它时经环境变量给定，之后改不了）：常驻的 CLI 每轮用同一个令牌开新凭据，新的顶替旧的，两轮之间没有开着的凭据。做成的调用记在凭据里，会话循环拿去做一轮一撤销、组件卡、当场建议。

use std::sync::{Arc, Mutex, MutexGuard, Weak};

use serde_json::Value;

use crate::{decode, render, tool_call, Ctx, Engine, ToolOut};

/// 软件起 kb-mcp 时给它的环境变量：令牌。
pub const ENV_TURN: &str = "KB_TURN";
/// 这一轮不交给模型的命令（逗号分隔）：kb-mcp 只拿它排工具表，真正的禁用在凭据里。
pub const ENV_TURN_DENY: &str = "KB_TURN_DENY";
/// 超限时给模型的工具结果（软件内对话和外部进程同一句）。
pub const OVER_LIMIT: &str = "超过本轮工具调用上限";

/// 凭据名下做成的一次调用。
#[derive(Clone)]
pub struct Done {
    pub name: String,
    pub args: Value,
    pub raw: Value,
}

pub struct TurnGrant {
    pub token: String,
    ctx: Ctx,
    max_calls: usize,
    /// 只记成"待确认"、不执行的命令（整理的 `[organize] confirm`）：和软件内 AI 一样，调用时只算一遍结果，记在 `held`。
    hold: Vec<String>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    closed: bool,
    used: usize,
    over: bool,
    done: Vec<Done>,
    /// `done` 里已经被 `claim` 认走的下标。
    claimed: Vec<usize>,
    /// 记下的待确认：（命令名，换回长 id 的参数，摘要），同样的一条只记一次。
    held: Vec<(String, Value, String)>,
}

/// 开着的凭据。只存弱引用：拿着凭据的那一轮丢掉它，这里自然认不出来了。
#[derive(Default)]
pub(crate) struct Grants(Mutex<Vec<Weak<TurnGrant>>>);

/// 给一个新起的 kb-mcp 的令牌：现生成的 ULID，带 80 位随机数；管道本来就只许当前用户连。
pub fn new_token() -> String {
    ulid::Ulid::generate().to_string()
}

impl Engine {
    /// 以 `token` 开一张凭据，顶替同一令牌的旧凭据。`ctx` 就是软件内对话执行工具时用的那一份（actor、会话、模型、禁用名单）。
    pub fn grant(&self, token: &str, ctx: Ctx, max_calls: usize, hold: Vec<String>) -> Arc<TurnGrant> {
        let grant = Arc::new(TurnGrant { token: token.into(), ctx, max_calls, hold, state: Mutex::default() });
        let mut all = self.grants.0.lock().expect("凭据表锁坏了");
        all.retain(|g| g.upgrade().is_some_and(|g| g.token != token));
        all.push(Arc::downgrade(&grant));
        grant
    }

    pub fn granted(&self, token: &str) -> Option<Arc<TurnGrant>> {
        let all = self.grants.0.lock().expect("凭据表锁坏了");
        all.iter().filter_map(Weak::upgrade).find(|g| g.token == token)
    }
}

impl TurnGrant {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("凭据锁坏了")
    }

    /// 以这张凭据的身份执行一次工具调用。执行期间一直拿着锁，所以 `close` 返回时不会还有写到一半的。
    pub fn call(&self, engine: &Engine, name: &str, args: Value) -> Result<ToolOut, String> {
        let mut state = self.state();
        if state.closed {
            return Err("这一轮对话已经结束".into());
        }
        if state.used >= self.max_calls {
            state.over = true;
            return Err(OVER_LIMIT.into());
        }
        state.used += 1;
        if self.hold.iter().any(|h| h == name) {
            return self.hold(engine, &mut state, name, args);
        }
        let out = tool_call(engine, name, args.clone(), &self.ctx)?;
        state.done.push(Done { name: name.into(), args, raw: out.raw.clone() });
        Ok(out)
    }

    /// 认领一次做成的调用的原始结果（按工具名和原样参数对上，每次只认一回）。
    pub fn claim(&self, name: &str, args: &Value) -> Option<Value> {
        let mut state = self.state();
        let i = (0..state.done.len()).find(|i| !state.claimed.contains(i) && state.done[*i].name == name && state.done[*i].args == *args)?;
        state.claimed.push(i);
        Some(state.done[i].raw.clone())
    }

    /// 待确认的命令：参数换回长 id，只算一遍（`preview`，参数和当前状态都对才记），记下摘要，给模型一句"已记下"。
    /// 凭据的禁用名单里照样有要确认的命令（夹在 batch 里会被直接执行、绕过确认，命令层每一步都查名单）；只有这里预览时把它们摘出去。
    fn hold(&self, engine: &Engine, state: &mut State, name: &str, mut args: Value) -> Result<ToolOut, String> {
        decode(&engine.schema(name).map_err(|e| e.to_string())?, &mut args, engine.store())?;
        let ctx = Ctx { deny: self.ctx.deny.iter().filter(|d| !self.hold.contains(d)).cloned().collect(), session: self.ctx.session.clone(), model: self.ctx.model.clone(), ..Ctx::new(self.ctx.actor) };
        let out = engine.preview(name, args.clone(), &ctx).map_err(|e| e.to_string())?;
        let label = out["summary"].as_str().unwrap_or(name).to_string();
        if !state.held.iter().any(|(n, a, _)| n == name && *a == args) {
            state.held.push((name.into(), args, label.clone()));
        }
        let raw = serde_json::json!({ "held": true, "summary": label });
        let text = render(&raw, engine.store(), &engine.settings().output)?;
        Ok(ToolOut { raw, text })
    }

    /// 这一轮记下的待确认（取走）。
    pub fn take_held(&self) -> Vec<(String, Value, String)> {
        std::mem::take(&mut self.state().held)
    }

    /// 作废：之后的调用一律拒绝。返回（这一轮做成的全部调用，有没有撞过次数上限）。
    pub fn close(&self) -> (Vec<Done>, bool) {
        let mut state = self.state();
        state.closed = true;
        (state.done.clone(), state.over)
    }
}
