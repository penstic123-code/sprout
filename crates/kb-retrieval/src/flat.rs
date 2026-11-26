//! 暴力余弦：逐块算点积，rayon 并行，部分排序取前 k。

use std::collections::HashMap;

use kb_domain::Id;
use rayon::prelude::*;

use crate::nearest::Nearest;

#[derive(Default)]
pub struct Flat {
    rows: HashMap<(Id, u32), Vec<f32>>,
}

impl Nearest for Flat {
    fn put(&mut self, id: Id, block: u32, vec: Vec<f32>) {
        self.rows.insert((id, block), vec);
    }

    fn remove(&mut self, id: Id, block: u32) {
        self.rows.remove(&(id, block));
    }

    fn vectors_of(&self, id: Id) -> Vec<Vec<f32>> {
        self.rows.iter().filter(|((n, _), _)| *n == id).map(|(_, v)| v.clone()).collect()
    }

    fn top(&self, query: &[f32], k: usize) -> Vec<(Id, u32, f32)> {
        let mut all: Vec<_> = self.rows.par_iter().map(|(&(id, b), v)| (id, b, v.iter().zip(query).map(|(a, b)| a * b).sum::<f32>())).collect();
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
