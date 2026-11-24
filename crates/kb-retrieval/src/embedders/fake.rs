//! 测试用：按字符哈希进 64 维再归一，不用下载模型。共用字越多越近，没有语义。

use crate::embedder::{normalize, Embedder};

const DIM: usize = 64;

pub struct Fake;

impl Embedder for Fake {
    fn model(&self) -> &str {
        "fake"
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        Ok(texts
            .iter()
            .map(|t| {
                let mut v = vec![0.0; DIM];
                for c in t.chars() {
                    v[(c as usize).wrapping_mul(2654435761) % DIM] += 1.0;
                }
                normalize(&mut v);
                v
            })
            .collect())
    }
}
