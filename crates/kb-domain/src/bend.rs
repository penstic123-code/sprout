//! 手动弯线（design/line-bend.md）：一条关系的线被拖过的那一点。是布局（存 SQLite），不是关系内容（不进 Markdown）。
//! 点记在两头中心连成的弦上，所以卡片怎么移、在哪个空间、多大缩放下画，弯法都跟着两头走。

use serde::{Deserialize, Serialize};

use crate::{Id, RelationKind};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Bend {
    pub from: Id,
    pub to: Id,
    pub kind: RelationKind,
    /// [沿弦, 离弦]：线在参数 0.5 处经过的点，按弦 d = B − A 和它的法向 (−d.y, d.x) 记（`point`）。
    pub at: [f32; 2],
}

impl Bend {
    /// 由关系的身份（两头和类型）算出的固定 id：表的主键、Change 的身份都是它。
    /// 不另发随机 id：同一条关系不论谁先写、写几次，都落在同一行上，撤销冲突检测才认得出是同一个对象。
    pub fn id_of(from: Id, to: Id, kind: &RelationKind) -> Id {
        let tag: &[u8] = match kind {
            RelationKind::Reference => b"r",
            RelationKind::Contains => b"c",
            RelationKind::Semantic(t) => t.as_bytes(),
        };
        let sep: &[u8] = if matches!(kind, RelationKind::Semantic(_)) { b"s" } else { b"" };
        let bytes = from.0.to_le_bytes().into_iter().chain(to.0.to_le_bytes()).chain(sep.iter().copied()).chain(tag.iter().copied());
        // FNV-1a 128 位：不用标准库的哈希，因为它不保证跨版本稳定，而这个值是表的主键。
        Id(bytes.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ b as u128).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)))
    }

    pub fn id(&self) -> Id {
        Self::id_of(self.from, self.to, &self.kind)
    }

    /// 弦 a→b 上 at 对应的点。
    pub fn point(a: [f32; 2], b: [f32; 2], at: [f32; 2]) -> [f32; 2] {
        let d = [b[0] - a[0], b[1] - a[1]];
        [a[0] + at[0] * d[0] - at[1] * d[1], a[1] + at[0] * d[1] + at[1] * d[0]]
    }

    /// `point` 的反算：点 p 在弦 a→b 上的 at。两头重合时没有弦（这时线也画不出来，拖不到）。
    pub fn offset(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> [f32; 2] {
        let (d, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let l2 = d[0] * d[0] + d[1] * d[1];
        [(v[0] * d[0] + v[1] * d[1]) / l2, (d[0] * v[1] - d[1] * v[0]) / l2]
    }
}
