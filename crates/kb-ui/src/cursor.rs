//! 鼠标指针该是什么样：控件命中时顺手报一个，整帧只留一个交给调用方（`Output::cursor`），窗口里只在一处设指针（kb-app cursor.rs）。
//! 规矩（主人 2026-11-29）：钮、菜单项、链接是手；能拖的把手、滑杆、标题行是张开的手，按着时握拳；卡片和空白是箭头，拖着时握拳；
//! 能打字的地方是 I 形；能改大小的边角是双箭头；灰掉的控件是箭头。只吞点击的蒙层、滚动区、"点外面收起"不报，所以不会出手。
//! 谁说了算和点击同一套：指针只归登记了它的最上面一层（hits.rs）；同一层里先摆的先接按下，指针样子也听它的。

use crate::{Rect, ui::Ui};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Grab,
    Grabbing,
    Text,
    Cross,
    ResizeEw,
    ResizeNs,
    ResizeNwSe,
    ResizeNeSw,
}

impl Ui<'_> {
    /// 调用方自己认点击的一块（不走控件的链接、能拖的条、能打字的纸）：指针在它上面、归当前这一层时用这个样子。
    /// 在它上面的钮要先摆：先报的算数。
    pub fn cursor_over(&mut self, rect: Rect, cursor: Cursor) {
        if self.reaches(rect) {
            self.cursor.get_or_insert(cursor);
        }
    }

    /// 正拖着什么：到松手为止都是这个样子，指针跑到别的控件、别的层上也不变。
    pub fn cursor_hold(&mut self, cursor: Cursor) {
        self.held.get_or_insert(cursor);
    }
}
