//! 一张卡 → `notes/<文件名>.md`，它引用的附件 → `files/`（design/export.md 第 3 节）。
//! frontmatter 只留 `id`（导回本软件时身份不变）、`aliases` 和用户的属性；软件内部的状态和关系不导。

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use kb_domain::{markdown, media, Node, Props};

use super::names::Names;

/// 一篇笔记的全文。
pub fn render(node: &Node, props: Option<&Props>, names: &Names) -> String {
    let mut s = format!("---\nid: {}\n", node.id);
    if !node.aliases.is_empty() {
        s += &format!("aliases: {}\n", serde_json::to_string(&node.aliases).expect("字符串列表必能转 JSON"));
    }
    // 属性原文照抄，写法同存储（kb-store md_props）：`名:原文`，原文自带冒号后的空格和续行。
    for (k, raw) in props.into_iter().flatten() {
        s += &format!("{k}:{raw}\n");
    }
    s + "---\n" + &names.relink(&node.body)
}

/// 附件从 `<库>/files/` 复制到 `<目标>/files/`，同一份只复制一次。
pub struct Files {
    from: PathBuf,
    to: PathBuf,
    done: HashSet<String>,
    pub copied: usize,
    /// 正文里引用了、库里却没有的文件（链接照样留着）。
    pub missing: Vec<String>,
}

impl Files {
    pub fn new(vault: &Path, out: &Path) -> Files {
        Files { from: vault.join(media::FILES_DIR), to: out.join(media::FILES_DIR), done: HashSet::new(), copied: 0, missing: Vec::new() }
    }

    /// 复制正文里所有指向 `files/` 的链接和图片的目标。写不进目标文件夹是错误（停下）；源文件不在只记下。
    pub fn copy(&mut self, body: &str) -> Result<(), String> {
        let prefix = format!("{}/", media::FILES_DIR);
        for r in markdown::refs(body).into_iter().filter(|r| !r.wiki) {
            let Some(name) = media::path(&r.dest).and_then(|p| p.strip_prefix(&prefix).map(str::to_string)) else { continue };
            if !self.done.insert(name.clone()) {
                continue;
            }
            let src = self.from.join(&name);
            if !src.is_file() {
                self.missing.push(name);
                continue;
            }
            let dst = self.to.join(&name);
            if let Some(dir) = dst.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("建不了 {}：{e}", dir.display()))?;
            }
            fs::copy(&src, &dst).map_err(|e| format!("复制不了 {name}：{e}"))?;
            self.copied += 1;
        }
        Ok(())
    }
}
