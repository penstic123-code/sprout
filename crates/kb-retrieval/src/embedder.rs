//! 向量模型的接口。一个实现一个文件，在 embedders/ 里；登记在 registry.rs。

pub trait Embedder: Send + Sync {
    /// 模型名，写进 embedding 表的 model 列；换了名字整表重建。
    fn model(&self) -> &str;
    /// 把一批文本变成向量（长度归一）。
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
    /// 搜索问句的向量。有的模型问句要加指令前缀，默认和正文一样。
    fn embed_query(&self, text: &str) -> Result<Vec<f32>, String> {
        let mut v = self.embed(&[text.to_string()])?;
        Ok(v.remove(0))
    }
}

/// 向量长度归一，余弦相似度就是点积。
pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}
