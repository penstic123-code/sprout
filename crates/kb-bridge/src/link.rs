//! 谁拥有这个库，别人怎么够到它（docs/architecture.md 3.1「一个库一个主人」）：
//! - 程序（kb-app）用 `claim` 拿库：别人开着就请它让（kb-mcp 会让，kb-cli 一次性命令做完自己就放），等到锁空出来；
//!   拿到后用 `serve` 开管道，转发来的调用排进它的命令线程。另一个程序窗口开着同一个库时不让，`claim` 报错。
//! - kb-cli、kb-mcp 用 `Link`：有主人的管道就转发过去；没有就自己开库当主人（kb-mcp 同时开管道，让别人转发给它、程序来了就让）。
//!   主人只有锁、还没开管道（程序正在打开、或是一次性的 kb 命令）时就等。

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use kb_command::Engine;
use kb_domain::StoreError;
use kb_store::Vault;
use serde_json::{json, Value};

use crate::{
    call::{answer, Call, Msg},
    pipe,
};

/// 库被别人拿着、又没有管道可转发时，隔这么久再看一眼。
const POLL: Duration = Duration::from_millis(50);

/// 程序拿库时最多等这么久：别的程序拿着锁又没有管道可转发，等它放开；过了就回一句人话，由启动的错误框说出来，不能让程序无声地挂着。
/// 和 kb-app 重启换库的限期（library.rs `RELAUNCH_WAIT`）同一量级。
const CLAIM_WAIT: Duration = Duration::from_secs(10);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// 问主人一句，拆开它的回答。`Ok(None)` = 没有主人的管道。
fn ask(name: &str, msg: &Msg) -> Result<Option<Result<Value, String>>, String> {
    let Some(reply) = pipe::ask(name, &serde_json::to_value(msg).map_err(text)?).map_err(text)? else { return Ok(None) };
    serde_json::from_value(reply).map(Some).map_err(text)
}

fn waiting(told: &mut bool) {
    if !std::mem::replace(told, true) {
        eprintln!("知识库正被另一个程序打开，等它放开……");
    }
    thread::sleep(POLL);
}

/// 管道名要规范路径，文件夹得先在：新库第一次打开时先建出来（Vault::open 本来也会建）。
fn pipe_name(dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(text)?;
    pipe::name(dir).map_err(text)
}

/// 程序拿库：拿不到就请现在的主人让，等锁空出来。另一个程序窗口拿着时它不让，回错。
pub fn claim(dir: &Path) -> Result<Vault, String> {
    claim_within(dir, CLAIM_WAIT)
}

fn claim_within(dir: &Path, wait: Duration) -> Result<Vault, String> {
    let name = pipe_name(dir)?;
    let (mut told, deadline) = (false, Instant::now() + wait);
    loop {
        match Vault::open(dir) {
            Ok(v) => return Ok(v),
            Err(StoreError::Busy) => {
                // 让了的主人先关管道再放锁，所以下一圈不会再问到它；问到的是又抢回去的 kb-mcp，就再请一次。
                if let Some(Err(refused)) = ask(&name, &Msg::Yield)? {
                    return Err(refused);
                }
                if Instant::now() >= deadline {
                    return Err("知识库正被另一个程序使用".into());
                }
                waiting(&mut told);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// 程序当主人：开管道，转发来的调用交给 `on_call`（程序把它排进命令线程）。丢掉返回值 = 关管道。
pub fn serve(dir: &Path, mut on_call: impl FnMut(Call) -> Result<Value, String> + Send + 'static) -> Result<pipe::Listener, String> {
    let handler = move |msg: Value| {
        let reply = match serde_json::from_value(msg) {
            Ok(Msg::Call(call)) => on_call(call),
            Ok(Msg::Yield) => Err("这个知识库已经在程序里开着".to_string()),
            Err(e) => Err(format!("看不懂的请求：{e}")),
        };
        (json!(reply), false)
    };
    pipe::listen(&pipe_name(dir)?, handler, || {}).map_err(text)
}

/// 自己当主人时手里的库。
#[derive(Clone)]
pub struct Own {
    pub vault: Arc<Vault>,
    pub engine: Arc<Engine>,
}

/// kb-cli、kb-mcp 够到库的唯一入口。
pub struct Link {
    dir: PathBuf,
    name: String,
    /// 自己当主人时开不开管道：kb-mcp 开（常驻，别人要转发给它，程序来了要让）；kb-cli 是一次性的，不开。
    serve: bool,
    /// 自己开库之后调一次（接检索等）。
    on_open: Box<dyn Fn(&Arc<Vault>) + Send + Sync>,
    /// 让出时管道线程把它清空：库随最后一个引用关掉、放锁。
    own: Arc<Mutex<Option<Own>>>,
}

impl Link {
    pub fn new(dir: &Path, serve: bool, on_open: impl Fn(&Arc<Vault>) + Send + Sync + 'static) -> Result<Link, String> {
        Ok(Link { dir: dir.into(), name: pipe_name(dir)?, serve, on_open: Box::new(on_open), own: Arc::default() })
    }

    /// 执行一次调用：自己是主人就在本进程做，否则转发给主人。两条路都是 `answer`，结果一样。
    pub fn call(&self, call: &Call) -> Result<Value, String> {
        // 带令牌的调用只有发令牌的那个主人认：绝不自己开库。
        if call.turn.is_some() {
            return self.ask_owner(call)?.ok_or_else(|| "发起这一轮对话的软件已经关了".to_string());
        }
        let mut told = false;
        loop {
            if let Some(own) = self.held()? {
                return answer(&own.engine, call, None).reply;
            }
            if let Some(reply) = ask(&self.name, &Msg::Call(call.clone()))? {
                return reply;
            }
            // 没有管道：库空着就自己开；被拿着（主人还没开管道，或本进程另一条线程刚开）就等一下再来
            match Vault::open(&self.dir) {
                Ok(v) => _ = self.adopt(v)?,
                Err(StoreError::Busy) => waiting(&mut told),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// 只问现在的主人，没有主人就回 None，绝不自己开库（`kb here`：发话钩子不能去抢库）。
    pub fn ask_owner(&self, call: &Call) -> Result<Option<Value>, String> {
        ask(&self.name, &Msg::Call(call.clone()))?.transpose()
    }

    /// 要在本进程拿着库做的事（kb-cli 的 chat、导入导出这类不是一次命令调用的）：自己开得了库就给库，主人在别的进程（有管道）回 None。
    pub fn local(&self) -> Result<Option<Own>, String> {
        let mut told = false;
        loop {
            if let Some(own) = self.held()? {
                return Ok(Some(own));
            }
            match Vault::open(&self.dir) {
                Ok(v) => return self.adopt(v).map(Some),
                Err(StoreError::Busy) if pipe::exists(&self.name).map_err(text)? => return Ok(None),
                Err(StoreError::Busy) => waiting(&mut told),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    fn held(&self) -> Result<Option<Own>, String> {
        Ok(self.own.lock().map_err(text)?.clone())
    }

    fn adopt(&self, vault: Vault) -> Result<Own, String> {
        let vault = Arc::new(vault);
        (self.on_open)(&vault);
        let engine = Arc::new(Engine::new(vault.clone(), kb_command::Settings::load_or_default(&self.dir)));
        let own = Own { vault, engine };
        *self.own.lock().map_err(text)? = Some(own.clone());
        if self.serve {
            // 开不了管道（极少见）也照样能用，只是别人要等到这个进程退出
            if let Err(e) = self.listen() {
                eprintln!("开不了本机管道，别的程序要等这个进程退出才能用这个库：{e}");
            }
        }
        Ok(own)
    }

    /// kb-mcp 当主人时的管道：转发来的调用在本进程做；程序来请就让——回完这句关管道，再清掉手里的库（随之放锁）。
    fn listen(&self) -> io::Result<()> {
        let (own, gone) = (self.own.clone(), self.own.clone());
        let handler = move |msg: Value| {
            let held = own.lock().ok().and_then(|o| o.clone());
            match serde_json::from_value(msg) {
                Ok(Msg::Call(call)) => (json!(held.map_or_else(|| Err("库已经让出去了，请重试".to_string()), |o| answer(&o.engine, &call, None).reply)), false),
                Ok(Msg::Yield) => (json!(Ok::<Value, String>(Value::Null)), true),
                Err(e) => (json!(Err::<Value, String>(format!("看不懂的请求：{e}"))), false),
            }
        };
        let on_stop = move || {
            if let Ok(mut o) = gone.lock() {
                o.take();
            }
        };
        pipe::listen(&self.name, handler, on_stop).map(pipe::Listener::detach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 锁被拿着又没有管道：限时到了回一句人话，不是一直等。
    #[test]
    fn claim_gives_up_when_the_lock_is_held_without_a_pipe() {
        let dir = std::env::temp_dir().join(format!("kb-claim-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let held = Vault::open(&dir).unwrap();
        let t = Instant::now();
        let e = claim_within(&dir, Duration::from_millis(300)).err().expect("锁被拿着不该拿得到");
        assert_eq!(e, "知识库正被另一个程序使用");
        assert!(t.elapsed() < Duration::from_secs(5));
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
