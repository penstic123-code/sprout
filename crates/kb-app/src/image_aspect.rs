//! 图片的宽高比（kb-scene cull.rs `Aspect`）：卡多高要它，图才能整张放下（design/canvas-objects.md「卡多高」）。
//! 只读文件头（不解码），在白板的后台重建里调；每张图读一次记住——图文件放进库后不再改。

use std::{collections::HashMap, path::PathBuf, sync::{Arc, Mutex}};

use kb_scene::cull::Aspect;

/// 知识库文件夹 root 里的图（src 是相对路径）的宽 / 高；读不出是 None（也记住，不反复读坏文件）。
pub fn reader(root: PathBuf) -> Aspect {
    let seen: Mutex<HashMap<String, Option<f32>>> = Mutex::default();
    Arc::new(move |src: &str| {
        if let Some(&a) = seen.lock().expect("图片比例锁坏了").get(src) {
            return a;
        }
        let a = image::image_dimensions(root.join(src)).ok().filter(|(_, h)| *h > 0).map(|(w, h)| w as f32 / h as f32);
        seen.lock().expect("图片比例锁坏了").insert(src.to_owned(), a);
        a
    })
}
