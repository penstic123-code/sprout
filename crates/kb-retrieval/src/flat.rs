//! 暴力余弦：逐块算点积，rayon 并行，部分排序取前 k。

use std::collections::HashMap;

use kb_domain::Id;
use rayon::prelude::*;

use crate::nearest::Nearest;

#[derive(Default)]
pub struct Flat {
    /// 按卡分组：`vectors_of` 只取这张卡的块，不扫全表。
    rows: HashMap<Id, HashMap<u32, Vec<f32>>>,
}

impl Nearest for Flat {
    fn put(&mut self, id: Id, block: u32, vec: Vec<f32>) {
        self.rows.entry(id).or_default().insert(block, vec);
    }

    fn remove(&mut self, id: Id, block: u32) {
        if let Some(blocks) = self.rows.get_mut(&id) {
            blocks.remove(&block);
            if blocks.is_empty() {
                self.rows.remove(&id);
            }
        }
    }

    fn vectors_of(&self, id: Id) -> Vec<Vec<f32>> {
        self.rows.get(&id).map(|b| b.values().cloned().collect()).unwrap_or_default()
    }

    fn top(&self, query: &[f32], k: usize) -> Vec<(Id, u32, f32)> {
        let mut all: Vec<_> = self
            .rows
            .par_iter()
            .flat_map_iter(|(&id, blocks)| blocks.iter().map(move |(&b, v)| (id, b, v.iter().zip(query).map(|(a, b)| a * b).sum::<f32>())))
            .collect();
        let order = |a: &(Id, u32, f32), b: &(Id, u32, f32)| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1));
        // 只要前 k：先线性选出前 k 个，再只排这 k 个，不为丢掉的大多数付全排序的 n log n。
        if k < all.len() {
            all.select_nth_unstable_by(k, order);
            all.truncate(k);
        }
        all.sort_unstable_by(order);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_of_only_that_card_and_remove_drops_empty_card() {
        let mut f = Flat::default();
        f.put(Id(1), 0, vec![1.0]);
        f.put(Id(1), 1, vec![2.0]);
        f.put(Id(2), 0, vec![3.0]);
        assert_eq!(f.vectors_of(Id(1)).len(), 2);
        f.remove(Id(2), 0);
        assert!(f.vectors_of(Id(2)).is_empty());
        assert_eq!(f.top(&[1.0], 10).len(), 2);
    }
}
