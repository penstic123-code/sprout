//! 本地 bge-small-zh：candle 跑 BERT，取 CLS 向量再归一。数据不出电脑。
//! 首次 `open` 会下载模型文件（download.rs）。

use std::time::Duration;

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use tokenizers::{PaddingParams, Tokenizer, TruncationParams};

use crate::{
    download,
    embedder::{normalize, Embedder},
    settings::BgeSettings,
};

pub struct Bge {
    model: BertModel,
    tokenizer: Tokenizer,
    name: String,
    query_prefix: String,
}

impl Bge {
    pub fn open(s: &BgeSettings) -> Result<Bge, String> {
        let dir = download::models_dir(&s.model)?;
        download::ensure(&dir, &s.base_url, &s.files, Duration::from_secs(s.download_timeout_secs))?;
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let config: Config = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).map_err(|e| text(&e))?).map_err(|e| text(&e))?;
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| text(&e))?;
        tokenizer.with_padding(Some(PaddingParams::default()));
        tokenizer.with_truncation(Some(TruncationParams { max_length: s.max_tokens, ..Default::default() })).map_err(|e| text(&e))?;
        // 模型文件只读映射；下载完成后不会再被改动。
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DType::F32, &Device::Cpu) }.map_err(|e| text(&e))?;
        let model = BertModel::load(vb, &config).map_err(|e| text(&e))?;
        Ok(Bge { model, tokenizer, name: s.model.clone(), query_prefix: s.query_prefix.clone() })
    }

    fn run(&self, texts: &[String]) -> candle_core::Result<Vec<Vec<f32>>> {
        let enc = self.tokenizer.encode_batch(texts.to_vec(), true).map_err(candle_core::Error::msg)?;
        let grid = |f: fn(&tokenizers::Encoding) -> &[u32]| Tensor::new(enc.iter().map(|e| f(e).to_vec()).collect::<Vec<_>>(), &Device::Cpu);
        let (ids, types, mask) = (grid(|e| e.get_ids())?, grid(|e| e.get_type_ids())?, grid(|e| e.get_attention_mask())?);
        let hidden = self.model.forward(&ids, &types, Some(&mask))?;
        (0..texts.len())
            .map(|i| {
                let mut v = hidden.i((i, 0))?.to_vec1::<f32>()?;
                normalize(&mut v);
                Ok(v)
            })
            .collect()
    }
}

impl Embedder for Bge {
    fn model(&self) -> &str {
        &self.name
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        self.run(texts).map_err(|e| e.to_string())
    }

    fn embed_query(&self, text: &str) -> Result<Vec<f32>, String> {
        let mut v = self.embed(&[format!("{}{text}", self.query_prefix)])?;
        Ok(v.remove(0))
    }
}
