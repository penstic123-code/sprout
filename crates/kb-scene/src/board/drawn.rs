//! 这一帧画出来的实例（按 `SpaceView::items` 下标）：连线端点、跟卡笔迹、提议框、连接点都查它。
//! touched 记写过的下标，下一帧只清这些，不扫整张表。

use crate::edge::End;

#[derive(Default)]
pub struct Drawn {
    ends: Vec<Option<End>>,
    touched: Vec<usize>,
}

impl Drawn {
    /// 清掉上一帧记的，表长跟着这份缓存的实例数。
    pub fn reset(&mut self, len: usize) {
        for k in self.touched.drain(..) {
            if let Some(e) = self.ends.get_mut(k) {
                *e = None;
            }
        }
        self.ends.resize(len, None);
    }

    /// 记下第 k 项画在哪。同一项可能画两回（正在收起的框：框底和叠纸各一回）：touched 只记一次，连线从它找、不重复。
    pub fn mark(&mut self, k: usize, e: End) {
        if self.ends[k].replace(e).is_none() {
            self.touched.push(k);
        }
    }

    pub fn get(&self, k: usize) -> Option<&End> {
        self.ends[k].as_ref()
    }

    pub fn ends(&self) -> &[Option<End>] {
        &self.ends
    }

    /// 这一帧画了的下标（按画的先后）。
    pub fn touched(&self) -> &[usize] {
        &self.touched
    }
}
