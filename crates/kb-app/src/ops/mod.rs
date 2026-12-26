//! 界面发出的写入：一个命令线程执行（UI 线程不写盘、不等写入，architecture.md 第 3 节）。
//! 用户在画布上的每个动作都翻译成命令层的命令（和 CLI、AI 走同一条路），由 kb-store 的写入线程落盘；
//! 结果经快照回来：每个请求做完都回一个 `Applied`（票号、这次发布的快照版本、`Reply`），此时快照已经发布，界面凭票号和版本撤掉乐观的覆盖（overlay.rs）。
//! 撤销 / 重做的历史也在这个线程里，按"一次动作"为单位；AI 的一整轮（`Record`）也作为一组记进来。
//! 聊天的读写（读历史、建会话、存密钥、换模型）也在这里做，界面线程不碰磁盘；AI 怎么接在 ai.rs。
//! kb-cli、kb-mcp 经本机管道转发来的命令调用（kb-bridge）也排进这个线程：和界面的动作一个队列、进同一份撤销历史，
//! 写完快照照常发布，界面马上看到。

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicU64, Ordering}, mpsc::{self, RecvTimeoutError}}, thread};

mod backup_job;
mod delivery;
pub use delivery::Destination;
mod board;
mod picture;
pub use picture::PictureEdit;
mod history;
mod once;
mod read;
mod request;
mod search;
mod transfer;
#[cfg(test)]
mod tests;

pub use backup_job::wait as wait_backups;
pub use read::{canvas_at, component_at};
pub use request::{Applied, Reply, Request, Ticket};

/// 为异步 Read / Act 请求生成单调递增代际标签，供接收端丢弃过期回包。
pub fn next_tag() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use serde_json::{json, Value};

use crate::{ai::{Ai, SayError}, attach_files, board_steps as steps, organize_gate, organize_timer};
use history::History;
use transfer::Jobs;

/// 队列里的一件事：界面发的带票号，其余（命令线程自己、后台线程、管道排回来的）没有。
type Item = (Option<Ticket>, Request);

/// 命令线程自己和后台线程往队列里排请求的口子：一律不带票号，回复因此不会被界面当成它哪一次请求的回音。
#[derive(Clone)]
pub struct Back(mpsc::Sender<Item>);

impl Back {
    pub fn send(&self, req: Request) -> Result<(), mpsc::SendError<Item>> {
        self.0.send((None, req))
    }
}

/// 界面这一侧：只管发请求。
pub struct Ops {
    tx: mpsc::Sender<Item>,
    worker: Option<thread::JoinHandle<()>>,
    /// 本机管道（kb-bridge）：开着时 kb-cli、kb-mcp 的调用转发到这里。
    bridge: Option<kb_bridge::Listener>,
}

impl Drop for Ops {
    /// 关窗口：命令线程做完手上的请求，让正在跑的整理在当前一步停下并等它，再退出；这里等命令线程。
    /// 已发出的拖动、编辑都会写完，知识库随之正常关掉，不靠进程退出时被硬杀。
    fn drop(&mut self) {
        // 先关管道（等它答完手上那句），之后不会再有转发来的调用排在 Quit 后面；管道没了再放库，下一个主人才能建同名管道。
        self.bridge.take();
        let _ = self.tx.send((None, Request::Quit));
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl Ops {
    /// reply 在命令线程上调用（发个事件就返回）。
    /// wake：AI 一轮里每来一个事件调用一次（界面醒来取事件）。
    pub fn spawn(engine: Arc<Engine>, vault: PathBuf, reply: impl Fn(Applied) + Send + 'static, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        let back = Back(tx.clone());
        let vault_dir = vault.clone();
        // 聊天 AI 的 organize 命令经它起整理（organize_gate.rs）。
        let gate = Arc::new(organize_gate::Gate::new(back.clone()));
        engine.set_organizer({
            let gate = gate.clone();
            Arc::new(move || gate.trigger())
        });
        let worker = thread::spawn(move || {
            let ai = Ai::new(engine.clone(), vault.clone(), wake);
            // 本机 CLI 登没登录在后台查（几秒），查完回 `Logins`。
            let told = back.clone();
            ai.check_logins(move |l| _ = told.send(Request::Logins(l)));
            let mut w = Worker { engine, ai, vault, history: History::default(), timer: organize_timer::Timer::new(), back: back.clone(), jobs: Default::default(), images: Default::default(), view: Default::default(), failed: Default::default(), gate };
            // 第一件事：收拾空间（旧库第一次打开是把有包含关系的卡收进各自的框；之后没有要动的就不写）。系统写入，用 run 不用 act：不进用户的撤销栈。
            // 放在命令线程上，打开知识库不用等它。
            w.run("settle", json!({}));
            // 旧库里嵌着的子白板补上各自的颜色（每个库一次，进撤销栈）。
            w.tint_boards_once();
            // 固定系统页和模板对齐（模板后来加的块，旧库里的页面补上）：用 run 不用 act，是系统写入，不进撤销栈。
            for page in kb_domain::snapshot::SYSTEM_PAGES {
                w.run("update_page", json!({ "sync": page }));
            }
            // 每日整理的定时检查也在这里：等请求最多等到下一次看钟，每处理完一个请求或等到时刻都看一眼（按截止时刻，不靠超时）。
            // 整理本身在整理线程上跑（organize_timer.rs），期间请求照常处理；跑完它发 Organized 回来。
            loop {
                match rx.recv_timeout(w.timer.wait()) {
                    Ok((_, Request::Quit)) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok((_, Request::Remote(call, back))) => w.remote(&call, back),
                    Ok((_, Request::StartOrganize)) => w.start_organize(),
                    Ok((_, Request::Viewing(view))) => {
                        // 眼前这块也交给命令层：写板命令没给白板时落在这里（kb-command target.rs）。
                        w.engine.set_here(view.here, view.centre);
                        w.view = view;
                    }
                    Ok((_, Request::Busy(ids))) => w.engine.set_busy(ids),
                    Ok((_, Request::SetMapView(view))) => {
                        if let Err(e) = w.engine.store().set_map_view(&view) {
                            eprintln!("记不下地图镜头：{e}");
                        }
                    }
                    Ok((ticket, req)) => reply(w.step(ticket, req)),
                    Err(RecvTimeoutError::Timeout) => {}
                }
                w.timer.check(&w.engine, &w.vault, w.ai.organize_settings(), w.ai.info().conns.using(), back.clone());
                w.gate.publish(w.organize_problem(), w.timer.running());
            }
            w.timer.stop();
            // 聊天轮是游离线程：不停它们，本机 CLI 和 kb-mcp 在退出后会留成孤儿进程。等两个取消轮询周期，够线程醒来杀进程树。
            kb_ai::stop_turns(std::time::Duration::from_secs(2 * w.ai.settings().ai.claude.conn.limits.cancel_poll_secs));
            w.stop_transfers();
            // w 在这里释放：手里是命令层的最后一个强引用时，知识库就在这个线程上关掉（停监听、等写入线程）。
        });
        let pipe = Back(tx.clone());
        let bridge = kb_bridge::serve(&vault_dir, move |call| {
            let (back, answer) = mpsc::channel();
            pipe.send(Request::Remote(call, back)).map_err(|_| "程序正在关闭".to_string())?;
            answer.recv().map_err(|_| "程序正在关闭".to_string())?
        })
        .inspect_err(|e| eprintln!("开不了本机管道，kb 命令和 MCP 要等程序关掉才能用这个库：{e}"))
        .ok();
        // 没开成：本机 CLI 的知识库工具接不回来，让它们在 AI 连接里显示成问题，不显示"可用"。
        if bridge.is_none() {
            let _ = tx.send((None, Request::NoPipe));
        }
        Self { tx, worker: Some(worker), bridge }
    }

    /// ticket：界面要等回音的请求带上（`Outbox::send`），不要回音的（`Outbox::tell`）不带。
    pub fn send(&self, ticket: Option<Ticket>, req: Request) {
        let _ = self.tx.send((ticket, req));
    }
}

struct Worker {
    engine: Arc<Engine>,
    ai: Ai,
    vault: PathBuf,
    history: History,
    /// 每日整理：下次看钟的时刻、正在跑的整理线程。
    timer: organize_timer::Timer,
    /// 导入、导出线程把进度送回命令线程的口子。
    back: Back,
    /// 正在跑的导入、导出（各最多一个）。
    jobs: Jobs,
    images: crate::paste::ImageWriter,
    view: kb_bridge::View,
    /// 这个请求里失败的原因（`fail` 记下，`noted` 在请求只回 Done 时换成 `Reply::Failed`）：界面的状态条说一句，不只打日志。
    failed: std::cell::Cell<Option<String>>,
    /// 聊天 AI 的 organize 命令的入口：每转一圈公布整理的状态（organize_gate.rs）。
    gate: Arc<organize_gate::Gate>,
}


fn image_reply(result: Result<bool, String>) -> Reply {
    match result {
        Ok(true) => Reply::Said("已复制图片".into()),
        Ok(false) => Reply::Done,
        Err(e) => Reply::Failed(format!("复制图片失败：{e}")),
    }
}

impl Worker {
    /// 做一个请求，连同票号和它发布的快照版本一起回。版本前后各读一次：没变（失败、没东西可改）就是 None，界面当场撤掉这次的覆盖。
    /// 整理线程同时也在写时，后读的版本可能连它的一起算进去：只会让界面多等到那一版，不会早撤。
    fn step(&mut self, ticket: Option<Ticket>, req: Request) -> Applied {
        let before = self.engine.store().snapshot().rev;
        let reply = self.handle(req);
        let reply = self.noted(reply);
        let after = self.engine.store().snapshot().rev;
        Applied { ticket, rev: (after > before).then_some(after), reply }
    }

    fn handle(&mut self, req: Request) -> Reply {
        // 每个请求都按此刻最新的快照规划，不用界面手里可能过时的那份。
        let snap = self.engine.store().snapshot();
        self.failed.take();
        match req {
            Request::Shift { ids, delta, here, into } => {
                let written = self.batch(steps::drop_moves(&snap, self.engine.settings().space.geometry(), &ids, delta, here, into));
                // 同板上的挪动看得见。跨板才反馈，等写入成功后再给这一次的撤销。
                if into != here { return delivery::result(written, "已移进白板", &[], false); }
            }
            Request::Unplace(ids) => return self.take_off(&snap, ids),
            Request::Deliver { nodes, to } => return self.deliver(&snap, nodes, to),
            Request::SetProps { nodes, props } => {
                self.batch(steps::set_props(&nodes, &props));
            }
            Request::Reparent { nodes, to } => {
                self.batch(steps::reparent(&nodes, to));
            }
            Request::Create { pos, here, into, kind, style, title, body, from, enter_edit } => {
                return Reply::Created { inst: self.create(pos, here, into, kind, style, title, body, from), enter_edit };
            }
            Request::Frame { ids, here, into, at } => {
                // 新框的实例 id 在 place 那一步（results[1]）：界面凭它让新白板直接进改名。
                let made = self.act("new_frame", json!({ "ids": ids, "here": here, "into": into, "at": at }));
                return Reply::Framed(made.and_then(|o| o["results"][1]["instance"].as_str()?.parse().ok()));
            }
            Request::Picture { node, body, block, edit } => {
                if let Err(e) = self.edit_picture(&snap, node, &body, block, edit) { self.fail(e); }
            }
            Request::Discard(node) => self.discard(node),
            Request::KeepDemo { board, centre } => {
                let s = &self.engine.settings().space;
                self.batch(crate::demo_steps::keep(&snap, s.geometry(), s.pad, board, centre));
            }
            Request::RemoveDemo(board) => return self.remove_demo(&snap, board),
            Request::FreeTitle { node, title } => self.retitle_free(node, title),
            Request::Rewrite { node, range, old, new, join } => return Reply::Rewrote { node, ok: self.rewrite(&snap, node, range, &old, &new, join) },
            Request::Retitle { node, title, join } => return Reply::Rewrote { node, ok: self.typed("patch", json!({ "node": node, "title": title }), join) },
            Request::Resize { inst, pos, size } => _ = self.act("move", json!({ "instance": inst, "pos": pos, "size": size })),
            Request::Attach { files, at, here, into, theme } => return self.attach(&snap, files, attach_files::Spot { at, here, into }, &theme),
            Request::Insert { node, files, after } => {
                self.batch(steps::insert(node, &files, after));
            }
            Request::CopyCrop(png, intent) => return image_reply(self.images.copy_crop(&png, intent)),
            Request::CopyPhoto(path, stamp, intent) => return image_reply(self.images.copy_photo(&self.vault, &path, &stamp, intent)),
            Request::PastePhoto(stamp, live, off, pos) => {
                if !crate::paste::same_photo(&stamp) {
                    return self.handle(Request::Paste(pos));
                }
                _ = self.act("duplicate", json!({ "instances": live, "offset": [off, off] }));
            }
            Request::Paste(pos) => match crate::paste::take_board(self.engine.store(), &self.vault) {
                Ok(crate::paste::BoardPaste::Files(files)) => return Reply::Pasted(files),
                Ok(crate::paste::BoardPaste::Text { title, body }) => return Reply::PastedText { title, body, pos },
                Ok(crate::paste::BoardPaste::Empty) => {}
                Err(e) => self.fail(format!("读不了剪贴板：{e}")),
            },
            Request::DecideCards { nodes, accept } => {
                let name = if accept { "accept_card" } else { "reject_card" };
                let steps = nodes.iter().map(|n| json!({ "name": name, "args": { "node": n } })).collect();
                if self.batch(steps).is_some() {
                    let n = nodes.len();
                    return Reply::Undoable(if accept { format!("{n} 张闪卡已加入复习") } else { format!("已删除 {n} 张草稿") });
                }
                return Reply::Done;
            }
            Request::QuickPaste => match crate::paste::take(self.engine.store(), &self.vault) {
                Ok(files) => return Reply::QuickPasted(files),
                Err(e) => self.fail(format!("读不了剪贴板：{e}")),
            },
            Request::QuickSave { text, files, target } => {
                if text.trim().is_empty() && files.is_empty() { return Reply::Done; }
                self.quick_save(&text, &files, target.as_deref());
                if let Some(message) = self.failed.take() {
                    return Reply::QuickRetry { message, text, files, target };
                }
                return Reply::Said(if target.is_some() { "速记已放到白板" } else { "速记已存入收集盒" }.into());
            }
            Request::UndoSaved(op) => {
                if !self.history.undo.iter().any(|group| group.contains(&op)) {
                    return Reply::Said("这次操作已撤销或已失效".into());
                }
                self.history.typing = false;
                if !self.undo_group(vec![op]) {
                    return Reply::Failed("内容已变更，未撤销".into());
                }
                self.forget_turn();
                return Reply::Saved(crate::notice::Receipt::new("已撤销", None, &Value::Null));
            }
            Request::Undo => {
                self.undo();
                self.forget_turn();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Redo => {
                self.redo();
                self.forget_turn();
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Record(ops) => {
                if let Some(r) = self.record_turn(&snap, ops) {
                    return r;
                }
            }
            Request::Revert(ops) => {
                self.revert(ops);
                self.forget_turn();
            }
            Request::TurnGone => return Reply::AiChanged(None),
            Request::Open(id) => {
                let (session, messages) = self.ai.open(id);
                let undone = self.ai.undone(&messages);
                return Reply::Opened { session, messages, sessions: self.ai.sessions(), ai: self.ai.info(), proposals: self.ai.proposals(), settings: self.ai.settings(), undone };
            }
            Request::Say { session, text, picks } => match self.ai.say(session, text, picks) {
                Ok((session, turn)) => return Reply::Turn { session, turn },
                // 选的连接用不了：说缺了什么（带"去设置"），和「现在整理」同一个说法。
                Err(SayError::NoModel(problem)) => return Reply::NoModel(problem),
                Err(SayError::Failed(e)) => self.fail(format!("发不出去：{e}")),
            },
            Request::SetKey(key) => return Reply::Ai(self.ai.set_key(Some(&key))),
            Request::SetModel(task, m) => return Reply::Ai(self.ai.set_model(task, &m)),
            Request::SetEffort(e) => return Reply::Ai(self.ai.set_effort(&e)),
            Request::SetBackend(b) => {
                // 点选时顺便重查登录（用户可能刚装好、刚登录），回来再按新情况换一次。
                let back = self.back.clone();
                self.ai.check_logins(move |l| _ = back.send(Request::Logins(l)));
                return Reply::Ai(self.ai.set_backend(b));
            }
            Request::Logins(l) => {
                if let Some(info) = self.ai.set_logins(l) {
                    return Reply::Ai(info);
                }
            }
            Request::SetOrganize(t) => return Reply::Ai(self.ai.set_organize(&t)),
            Request::SetLook(path, v) => return Reply::Look(self.ai.set_look(path, v)),
            Request::Search(q) => return Reply::Found(q.clone(), self.search(&q), self.search_chats(&q)),
            Request::Read(name, args, tag) => return Reply::Read(name, self.run(name, args).unwrap_or_default(), tag),
            Request::ExcerptImage { name, png, args, tag } => return self.excerpt_image(&name, &png, args, tag),
            Request::Act("flashcard", args, 0) => return self.mark_cards(&snap, args),
            Request::Act("gather", args, 0) => return delivery::result(self.act("gather", args), "已移到目标白板", &[], false),
            Request::Act(name, args, tag) => return Reply::Read(name, self.act(name, args).unwrap_or_default(), tag),
            Request::Reading(mark) => return self.reading(mark),
            Request::MapViews => {
                let list = self.engine.store().map_views().inspect_err(|e| eprintln!("读不出地图镜头：{e}")).unwrap_or_default();
                return Reply::MapViews(list);
            }
            Request::Stats => {
                let ask = |name| self.run(name, json!({})).unwrap_or(Value::Null);
                return Reply::Stats { notes: ask("note_stats"), usage: ask("usage_days") };
            }
            Request::Arrange { space, region, pinned, spacing } => self.arrange(space, region, &pinned, spacing),
            Request::Canvas { region, rev } => return Reply::Canvas { region, rev, snap: canvas_at(&self.engine, region, rev) },
            Request::Component { id, rev } => return Reply::Component { id, rev, comp: component_at(&self.engine, id, rev) },
            Request::LongIds(ns) => return Reply::LongIds(ns.into_iter().map(|n| (n, self.engine.store().long_id(n).inspect_err(|e| eprintln!("短编号读不出：{e}")).ok().flatten())).collect()),
            Request::Keep(args) => return self.keep_answer(args),
            Request::Draw(args) => _ = self.act("draw", args),
            Request::Pen(path, value) => {
                let path: Vec<&str> = std::iter::once("pen").chain(path.iter().map(String::as_str)).collect();
                _ = self.ai.set_look(&path, value);
            }
            Request::ReadPick(on) => _ = self.ai.set_look(&["reader", "pick"], toml::Value::Boolean(on)),
            Request::ChatWidth(w) => _ = self.ai.set_look(&["chat", "width"], toml::Value::Float(f64::from(w))),
            Request::Page(args) => _ = self.act("update_page", args),
            Request::Blocks(moves) => {
                self.batch(steps::blocks(&moves));
            }
            Request::Erase(ids) => _ = self.act("erase", json!({ "strokes": ids })),
            Request::Restate { from, to, ty, confirm } => {
                self.act(if confirm { "confirm_relation" } else { "reject_relation" }, json!({ "from": from, "to": to, "type": ty }));
            }
            Request::Connect { from, to, ty, note, remove } => {
                let mut args = json!({ "from": from, "to": to, "type": ty });
                if remove {
                    args["remove"] = json!(true);
                } else if let Some(note) = note {
                    args["note"] = json!(note);
                }
                self.act("connect", args);
            }
            Request::Restyle { ids, edit } => return self.restyle(&snap, &ids, &edit),
            Request::SetCover { ids, file } => return self.set_cover(&ids, &file),
            Request::SetDeckCover { deck, file } => self.set_deck_cover(deck, &file),
            Request::Bend { from, to, ty, at } => _ = self.act("bend", json!({ "from": from, "to": to, "type": ty, "at": at })),
            Request::Accept { message, index } => {
                self.act("accept", json!({ "message": message, "index": index }));
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Decline { message, index } => {
                self.act("decline", json!({ "message": message, "index": index }));
                return Reply::Proposals(self.ai.proposals());
            }
            Request::Organized(ops) => {
                self.timer.finished(&self.vault);
                self.record(ops);
                return Reply::Sessions(self.ai.sessions(), self.ai.proposals());
            }
            Request::OrganizeNow => {
                if let Some(problem) = self.organize_problem() {
                    return Reply::NoModel(problem);
                }
                self.timer.now();
            }
            Request::OrganizeStop => self.timer.cancel(),
            Request::NoPipe => return Reply::Ai(self.ai.set_piped(false)),
            Request::Scan(sources) => self.scan(sources),
            Request::Import(sources) => {
                self.jobs.drop_scan();
                self.import(sources)
            }
            Request::Export { dir, notes, boards } => self.export(dir, notes, boards),
            Request::Backup(dir) => self.backup(dir),
            Request::Restore(zip) => self.restore(zip),
            Request::Push(reply) => return reply,
            Request::Stop(kind) => self.stop(kind),
            Request::Transfer { kind, phase, ops } => return self.transferred(kind, phase, ops),
            // 这几种由事件循环自己处理（StartOrganize、SetMapView 在上面循环里直接处理），到不了这里；万一到了就当没发生。
            Request::Quit | Request::StartOrganize | Request::Remote(..) | Request::Viewing(_) | Request::Busy(_) | Request::SetMapView(_) => {}
        }
        Reply::Done
    }

    /// 现在不能整理的原因：设置读不了、选的连接用不了。不悄悄吞掉：「现在整理」当场说，聊天 AI 的 organize 当场回。
    fn organize_problem(&self) -> Option<String> {
        if self.ai.organize_settings().is_none() {
            return Some(self.ai.info().error.clone().unwrap_or_default());
        }
        let conns = &self.ai.info().conns;
        conns.using().is_none().then(|| conns.problem().map_or_else(String::new, |p| p.to_string()))
    }

    /// 聊天 AI 的 organize 命令：入口已当场回过话，这里按当前状态再核一次，能起就起（不回 Reply）。
    fn start_organize(&mut self) {
        if self.organize_problem().is_none() {
            self.timer.now();
        }
    }

    fn record(&mut self, ops: Vec<String>) {
        self.history.record(ops);
    }

    /// 执行一个命令，返回它的结果；失败打印原因（界面还没有错误位置）。
    fn run(&self, name: &str, args: Value) -> Option<Value> {
        self.engine.exec(name, args, &Ctx::new(Actor::User)).inspect_err(|e| self.fail(format!("{name} 失败：{e}"))).ok()
    }

    /// 记下失败原因（日志照打）：请求若只回 Done，`noted` 把它换成 `Reply::Failed`，界面状态条说出来。
    fn fail(&self, msg: String) {
        eprintln!("{msg}");
        self.failed.set(Some(msg));
    }

    /// 请求做完要回的话：本来只回 Done、中途又失败过，就回 `Failed`；别的回复自带结果，失败留在日志里。
    fn noted(&self, r: Reply) -> Reply {
        match (self.failed.take(), r) {
            (Some(msg), Reply::Done) => Reply::Failed(msg),
            (Some(msg), Reply::Read("excerpt", Value::Null, tag)) =>
                Reply::Read("excerpt", json!({ "error": msg.replacen("excerpt 失败", "摘录失败", 1) }), tag),
            (_, r) => r,
        }
    }

    /// 一批步骤合成一次写入；没有步骤就不发（空 batch 命令层不收）。
    fn batch(&mut self, steps: Vec<Value>) -> Option<Value> {
        if steps.is_empty() { None } else { self.act("batch", json!({ "commands": steps })) }
    }

    /// 执行一次写入，成功就记成一次新动作（新动作让"重做"作废）。
    /// `undo` 走和 Ctrl+Z 同一条路（`undo_group`）：撤掉的操作从撤销栈里拿掉、进重做栈，撤销本身不当新动作记。
    fn act(&mut self, name: &str, args: Value) -> Option<Value> {
        if name == "undo" {
            let ops = args["ops"].as_array()?.iter().filter_map(|o| o.as_str().map(String::from)).collect();
            let complete = self.undo_group(ops);
            self.forget_turn();
            return complete.then(|| json!({ "ok": true }));
        }
        let out = self.run(name, args)?;
        if let Some(op) = out["op"].as_str() {
            self.record(vec![op.to_string()]);
        }
        Some(out)
    }
}
