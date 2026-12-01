//! 谁压在谁上面：卡画在哪一层，同一条规则管"画"和"点"。
//! 悬停的、选中的卡画在最上层（按过的卡到最上层，ui-redesign.md「白板编辑规矩」移动）；拖动中的卡另放一层，供界面叠在托盘上方。
//! cards.rs 选画到哪个 Vec 和 hit::Index 排命中顺序都读 `order`，两处不会再各排各的。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Base,
    Top,
    Drag,
}

pub fn order(hovered: bool, selected: bool, dragging: bool) -> Layer {
    if dragging {
        Layer::Drag
    } else if hovered || selected {
        Layer::Top
    } else {
        Layer::Base
    }
}
