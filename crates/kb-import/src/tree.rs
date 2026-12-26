//! 一个来源（文件或文件夹）里有什么：走一遍文件夹，按扩展名分类，再按 Obsidian 的规则把链接目标找到文件（design/inbox.md 5.4）。
//! 只读库外的文件、不改任何东西。

use std::{
    fs,
    path::{Path, PathBuf},
};

use kb_domain::media::Media;

/// 认得的文件种类；别的文件（`.canvas`、`.docx`、`.zip`……）不导入。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Markdown,
    Text,
    Media(Media),
    Pdf,
    Epub,
    /// `.json`：可能是别的 AI 的对话导出，是不是由内容定（chat.rs）。
    Json,
}

impl Kind {
    pub fn of(name: &str) -> Option<Kind> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "md" | "markdown" => Some(Kind::Markdown),
            "txt" => Some(Kind::Text),
            "pdf" => Some(Kind::Pdf),
            "epub" => Some(Kind::Epub),
            "json" => Some(Kind::Json),
            _ => Media::of(name).map(Kind::Media),
        }
    }

    /// 笔记以外的都是附件：被笔记引用就跟着笔记走，没人引用才自己成卡。
    pub fn attachment(self) -> bool {
        matches!(self, Kind::Media(_) | Kind::Pdf | Kind::Epub)
    }
}

pub struct Entry {
    /// 相对来源根的路径，`/` 分隔。
    pub rel: String,
    pub kind: Kind,
}

impl Entry {
    /// 文件名去掉扩展名：笔记和附件卡的标题。
    pub fn stem(&self) -> &str {
        let name = self.name();
        name.rsplit_once('.').map_or(name, |(s, _)| s)
    }

    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }

    /// 所在文件夹（相对来源根，根是空串）。
    pub fn folder(&self) -> &str {
        self.rel.rsplit_once('/').map_or("", |(f, _)| f)
    }
}

pub struct Tree {
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    /// 认不出、不导入的文件数（点开头的不算：那是别的软件自己的东西）。
    pub unknown: usize,
}

/// 走文件夹时跳过的：点开头的（`.obsidian/`、`.trash/`、`.git/`），别的不认识的文件按扩展名自然落掉。
fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

impl Tree {
    /// 一个文件就是只有它的一棵树（根是它所在的文件夹，所以没有子文件夹、不建主题卡）。
    pub fn read(source: &Path) -> Result<Tree, String> {
        let meta = fs::metadata(source).map_err(|e| format!("读不了 {}：{e}", source.display()))?;
        if meta.is_file() {
            let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let root = source.parent().map(Path::to_path_buf).unwrap_or_default();
            let entries: Vec<Entry> = Kind::of(&name).map(|kind| Entry { rel: name, kind }).into_iter().collect();
            let unknown = usize::from(entries.is_empty());
            return Ok(Tree { root, entries, unknown });
        }
        let (mut entries, mut unknown) = (Vec::new(), 0);
        walk(source, "", &mut entries, &mut unknown).map_err(|e| format!("读不了 {}：{e}", source.display()))?;
        // 按路径排：每次导入同一个文件夹，卡的先后（也就是重名加后缀的先后）都一样。
        entries.sort_by(|a, b| a.rel.cmp(&b.rel));
        Ok(Tree { root: source.to_path_buf(), entries, unknown })
    }

    pub fn path(&self, i: usize) -> PathBuf {
        self.root.join(&self.entries[i].rel)
    }

    /// 来源里有笔记或附件的文件夹（相对根，不含根），连同它们的上级。
    pub fn folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.entries {
            let mut f = e.folder();
            while !f.is_empty() {
                out.push(f.to_string());
                f = f.rsplit_once('/').map_or("", |(p, _)| p);
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// 链接目标 → 来源里的文件（design/inbox.md 5.4，依 Obsidian 的写法）：不分大小写、`\` 当 `/`；
    /// 先按"从链接所在文件夹出发"的相对路径找，再按来源根，最后按路径结尾唯一匹配（只写文件名、或写了一截路径）。
    /// 没写扩展名的目标是笔记（补 `.md`）。找不到或不唯一是 None：原样留着，不猜。
    pub fn resolve(&self, here: &str, target: &str) -> Option<usize> {
        let t = target.trim().replace('\\', "/");
        let t = t.trim_start_matches("./");
        if t.is_empty() {
            return None;
        }
        let t = if Kind::of(t).is_some() { t.to_string() } else { format!("{t}.md") };
        let low = t.to_lowercase();
        let find = |rel: &str| self.entries.iter().position(|e| e.rel.to_lowercase() == rel);
        if let Some(i) = join(here, &low).and_then(|p| find(&p)).or_else(|| join("", &low).and_then(|p| find(&p))) {
            return Some(i);
        }
        let tail = format!("/{low}");
        let mut hits = self.entries.iter().enumerate().filter(|(_, e)| {
            let r = e.rel.to_lowercase();
            r == low || r.ends_with(&tail)
        });
        match (hits.next(), hits.next()) {
            (Some((i, _)), None) => Some(i),
            _ => None,
        }
    }
}

/// 文件夹 + 相对路径，认 `.`、`..`；走出来源根是 None。
fn join(here: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = here.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.trim_start_matches('/').split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<Entry>, unknown: &mut usize) -> std::io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if hidden(&name) {
            continue;
        }
        let sub = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let ty = item.file_type()?;
        if ty.is_dir() {
            walk(&item.path(), &sub, out, unknown)?;
        } else if ty.is_file() {
            match Kind::of(&name) {
                Some(kind) => out.push(Entry { rel: sub, kind }),
                None => *unknown += 1,
            }
        }
    }
    Ok(())
}
