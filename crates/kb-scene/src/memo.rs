//! 跨帧记住纯函数的结果：键是调用方算好的 64 位摘要（撞上的概率可以忽略，同 kb-render text.rs 的缓存键），值是算好的结果。
//! 为什么要它：白板每帧把看得见的每张卡重画一遍，折行（measure.rs `wrap`）的参数一帧帧几乎不变，却每帧重算（一张卡十几次：
//! 标题均衡分行二分、先量后画两遍），一屏一百多张卡时光折行就占几毫秒。
//! 两代表：新的进 `cur`，`cur` 满了整代换成 `old`；`old` 里查到的挪回 `cur`。所以一直用到的不会被清掉（不会有一帧整屏重算），
//! 很久没用的随换代丢掉，不用帧号、不看钟，占的内存封顶两代。

use std::collections::HashMap;

/// 一代最多记几条：一屏几百张卡、每张十来条，留几屏的余量。
const GENERATION: usize = 8192;

pub struct Memo<V> {
    cur: HashMap<u64, V>,
    old: HashMap<u64, V>,
}

impl<V> Default for Memo<V> {
    fn default() -> Self {
        Memo { cur: HashMap::new(), old: HashMap::new() }
    }
}

impl<V: Clone> Memo<V> {
    /// 键 key 的结果：记过就取（值是引用计数的，克隆只加计数），没记过就算一次记下。
    pub fn get_or(&mut self, key: u64, make: impl FnOnce() -> V) -> V {
        if let Some(v) = self.cur.get(&key) {
            return v.clone();
        }
        let v = self.old.remove(&key).unwrap_or_else(make);
        if self.cur.len() >= GENERATION {
            self.old = std::mem::take(&mut self.cur);
        }
        self.cur.insert(key, v.clone());
        v
    }
}
