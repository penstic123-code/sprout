//! 向量模型的登记处：设置里的名字 -> 实现。加一个实现 = 加一个文件和这里一行。

use std::sync::Arc;

use crate::{
    embedder::Embedder,
    embedders::{bge, fake},
    settings::Settings,
};

pub fn build(s: &Settings) -> Result<Arc<dyn Embedder>, String> {
    match s.embedder.as_str() {
        "bge-small-zh" => Ok(Arc::new(bge::Bge::open(&s.bge)?)),
        "fake" => Ok(Arc::new(fake::Fake)),
        other => Err(format!("没有叫 {other} 的向量模型")),
    }
}
