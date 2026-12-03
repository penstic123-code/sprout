//! 慢慢明暗：在跑的东西（整理钮的星芒）用，全程序只有这一份。靠 kb-motion 的过渡来回走：每过半个周期把目标在 0 和 1 之间翻一下，
//! 过渡时长就是半个周期（主题 [motion] breath），最暗的透明度是 [ui.breath] opacity。调用方把返回值当 fade 乘上去；一直要重绘，所以只在真在跑时调。

use crate::{Id, ui::Ui};

impl Ui<'_> {
    /// 此刻的明暗（最暗的透明度到 1）。id：这一处的记号，每帧用同一个。
    pub fn breath(&mut self, id: Id) -> f32 {
        let half = self.theme.transition("breath");
        let low = self.theme.ui_style("breath", &[]).opacity;
        let target = ((self.now / half.secs()) as u64 & 1) as f32;
        let v = self.st.pop_motion.drive(id.part("breath").0, target, half, self.now);
        self.waiting = true;
        low + (1.0 - low) * v
    }
}
