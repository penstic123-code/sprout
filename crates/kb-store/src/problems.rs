//! 存储层碰到、但不该挡住使用的问题（读不了的笔记文件、被隔离的写入）：写入线程记下，界面安静地读出来显示。
//! 同一句话只记一次：监听事件和重读会反复碰到同一个坏文件。

use std::sync::{Arc, Mutex};

/// 最多留这么多条：界面只显示头几条，别让一个坏文件夹把内存撑起来。
const MAX: usize = 50;

#[derive(Clone, Default)]
pub struct Problems(Arc<Mutex<Vec<String>>>);

impl Problems {
    pub fn report(&self, msg: String) {
        let mut all = self.0.lock().expect("问题表锁坏了");
        if all.len() < MAX && !all.contains(&msg) {
            eprintln!("{msg}");
            all.push(msg);
        }
    }

    pub fn all(&self) -> Vec<String> {
        self.0.lock().expect("问题表锁坏了").clone()
    }
}
