//! `kb <知识库文件夹> here`：打印用户在软件里正看着的白板和选中的卡，给 AI 客户端的"用户发话"钩子用。
//! 钩子绝不能挡住用户发话：软件没开、没东西可说、出任何错、软件迟迟不回，都什么也不打印、照常退出（退出码 0）。
//! 只问现在的主人，从不自己开库。

use std::{path::Path, sync::mpsc, thread, time::Duration};

use kb_bridge::{Call, Link, HERE};
use kb_domain::Actor;
use serde_json::{json, Value};

pub fn run(dir: &Path) {
    // 文件夹不在就不动手：`Link::new` 会建目录，写错路径的钩子不该留下空文件夹。
    if !dir.is_dir() {
        return;
    }
    let Ok(settings) = kb_command::Settings::load(Some(dir)) else { return };
    let (tx, rx) = mpsc::channel();
    let dir = dir.to_path_buf();
    // 管道读写没有超时可设，放到线程里等；超时就直接退出进程。
    thread::spawn(move || {
        let call = Call { name: HERE.into(), args: json!({}), actor: Actor::Cli, text: true, turn: None };
        let _ = tx.send(Link::new(&dir, false, |_| {}).and_then(|link| link.ask_owner(&call)));
    });
    if let Ok(Ok(Some(Value::String(text)))) = rx.recv_timeout(Duration::from_millis(settings.here.timeout_ms))
        && !text.is_empty()
    {
        println!("{text}");
    }
}
