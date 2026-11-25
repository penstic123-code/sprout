//! 叠放卡组（皮肤 stack）：后面压着两张同样的纸，每张都是整张纸（sheet::paint：厚度、影子、纸外缘，不铺纸纹，纸色 fill2），
//! 各自歪着、错开一点，从这张卡的下沿和两侧露出来——和收起的框（frame.rs 的纸叠）同一个样子。
//! 错开的距离是 band；歪的角度让纸角正好挪出 band（角度 = band / 半个纸宽），所以纸越宽歪得越少，露出来的总是一窄条。

use kb_theme::NodeStyle;

use super::{Decoration, Geo};
use crate::{draw::Prim, painter::Painter, sheet};

pub struct Backs;

impl Decoration for Backs {
    fn under(&self, p: &mut Painter, b: &Geo, s: &NodeStyle) {
        if b.band < 0.5 {
            return;
        }
        let [x0, y0, x1, y1] = b.rect;
        let turn = b.band / ((x1 - x0) / 2.0);
        // 最下面的先画：右边那张往右下错开、顺时针歪；上面一张往左下错开、逆时针歪。
        for (angle, dx, dy) in [(turn, b.band, b.band), (-turn, -b.band * 0.5, b.band)] {
            let rect = [x0 + dx, y0 + dy, x1 + dx, y1 + dy];
            p.out.push(Prim::Turn { center: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0], angle });
            sheet::paint(p, rect, s, s.fill2, false);
            p.out.push(Prim::Unturn);
        }
    }
}
