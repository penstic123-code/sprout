//! 排版：固定长度和按比例分剩余空间。

use kb_ui::layout::{Axis, Item, Stack, stack};

#[test]
fn fixed_and_grow_share_the_row() {
    let spec = Stack { axis: Axis::Row, gap: 10.0, padding: 5.0 };
    let r = stack([100.0, 50.0, 400.0, 90.0], spec, &[Item::Fixed(60.0), Item::Grow(1.0), Item::Grow(2.0)]);
    // 内宽 290，减两个间距 20、固定 60，剩 210 按 1:2 分。
    assert_eq!(r[0], [105.0, 55.0, 165.0, 85.0]);
    assert_eq!([r[1][0], r[1][2]], [175.0, 245.0]);
    assert_eq!([r[2][0], r[2][2]], [255.0, 395.0]);
}

#[test]
fn column_stacks_downwards() {
    let spec = Stack { axis: Axis::Column, gap: 0.0, padding: 0.0 };
    let r = stack([0.0, 0.0, 80.0, 100.0], spec, &[Item::Fixed(30.0), Item::Grow(1.0)]);
    assert_eq!(r, vec![[0.0, 0.0, 80.0, 30.0], [0.0, 30.0, 80.0, 100.0]]);
}
