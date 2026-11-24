//! 控件的稳定标识：同时是命中、焦点、过渡状态表的 key（design/visual.md）。

use kb_scene::noise::hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub u64);

impl Id {
    pub fn new(name: &str) -> Self {
        Self(name.bytes().fold(0, |h, b| hash(h ^ b as u64)))
    }

    /// 同一个控件的第 n 个孩子（列表的第 n 行、标签页的第 n 个）。
    pub fn child(self, n: usize) -> Self {
        Self(hash(self.0 ^ hash(n as u64 + 1)))
    }

    /// 同一个控件的某个部分（旋钮、轨道、弹出层）。
    pub fn part(self, name: &str) -> Self {
        Self(hash(self.0 ^ Self::new(name).0))
    }
}
