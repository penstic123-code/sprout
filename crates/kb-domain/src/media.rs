//! 笔记里的媒体文件写在哪、是什么（design/canvas-objects.md「数据」）：Markdown 图片行的目标 ↔ 知识库里的相对路径，
//! 按扩展名分出图片 / 音频 / 视频。白板的卡片、编辑页、`attach` 都从这里取，所以规则只有这一份。

use crate::note::NOTES_DIR;

/// 附件文件夹：和 notes/ 并排，往里放文件只经 `Store::import_file`。
pub const FILES_DIR: &str = "files";

/// 认作图片的扩展名（小写）：`Media::of` 和编辑页选文件框的过滤用同一份。
pub const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// 媒体的种类，也是 `attach` 建出来的卡的功能名（frontmatter 的 kind）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Media {
    Image,
    Audio,
    Video,
}

impl Media {
    /// 按文件名的扩展名认（不分大小写）；不认识的不是媒体。
    pub fn of(name: &str) -> Option<Media> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            e if IMAGES.contains(&e) => Some(Media::Image),
            "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" => Some(Media::Audio),
            "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" => Some(Media::Video),
            _ => None,
        }
    }

    /// 卡的功能名：照片、录音、视频。
    pub fn kind(self) -> &'static str {
        match self {
            Media::Image => "photo",
            Media::Audio => "audio",
            Media::Video => "video",
        }
    }
}

/// `path` 的反函数：files/ 里的文件名 → 写进笔记的一行 Markdown 图片（音视频也用这个写法）。
/// 目标相对 notes/ 写成 `../files/<名>`，用尖括号包住，名字里有空格、括号也不用转义；alt 是说明文字。
pub fn line(file: &str, alt: &str) -> String {
    let alt = alt.replace(['[', ']', '\n'], " ");
    format!("![{}](<../{FILES_DIR}/{file}>)", alt.trim())
}

/// 正文里第一行图片指向的库内路径和它的种类（照片、录音、视频卡的那个文件：`attach` 写的就是这一行）；没有就是 None。
pub fn first(body: &str) -> Option<(String, Media)> {
    let p = crate::markdown::parse(body).into_iter().find_map(|b| match b.kind {
        crate::markdown::Kind::Image { dest } => path(&dest),
        _ => None,
    })?;
    let m = Media::of(&p)?;
    Some((p, m))
}

/// 正文引用的、取得出文字的附件：`files/` 里的图片（单独成段的图片行）和任何链接（PDF 就是一行链接）指向的文件，
/// 格式按 `extract::format`，去重、按出现顺序。只看名字不看文件在不在：文件后到时按名字就能找回引用它的卡。
pub fn attached(body: &str) -> Vec<String> {
    let prefix = format!("{FILES_DIR}/");
    let mut out: Vec<String> = Vec::new();
    for b in crate::markdown::parse(body) {
        let image = match &b.kind {
            crate::markdown::Kind::Image { dest } => Some(dest.as_str()),
            _ => None,
        };
        let links = b.runs.iter().filter_map(|r| match &r.mark {
            crate::markdown::Mark::Link(u) => Some(u.as_str()),
            _ => None,
        });
        for p in image.into_iter().chain(links).filter_map(path) {
            if p.starts_with(&prefix) && crate::extract::format(&p).is_some() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// 正文里指向 `files/` 的链接和图片，按出现顺序：(整个链接在原文里的字节范围, files/ 里的文件名)。
/// 不挑格式（zip 这类取不出字的也算附件）；怎么认链接听 `markdown::refs`，路径怎么解听 `path`。
pub fn links(src: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let name = |dest: &str| path(dest)?.strip_prefix(FILES_DIR)?.strip_prefix('/').map(str::to_string);
    crate::markdown::refs(src).into_iter().filter_map(|r| Some((r.src, name(&r.dest)?))).collect()
}

/// 摘要里的一行：指向 `files/` 的链接换成它的显示文字（图片去掉），不露出链接写法；
/// 这一行除了这些链接再没有自己的字（附件行）就是 None。
pub fn own_words(line: &str) -> Option<String> {
    let found = links(line);
    if found.is_empty() {
        return Some(line.to_string());
    }
    let plain = |s: &str| crate::markdown::parse(s).iter().map(|b| b.plain()).collect::<String>();
    let (mut rest, mut shown) = (line.to_string(), line.to_string());
    // 从后往前换，前面的范围才不动。
    for (at, _) in found.into_iter().rev() {
        let label = if line[at.clone()].starts_with('!') { String::new() } else { plain(&line[at.clone()]) };
        rest.replace_range(at.clone(), "");
        shown.replace_range(at, &label);
    }
    (!plain(&rest).trim().is_empty()).then_some(shown)
}

/// 图片目标（markdown.rs 读出来的 `Kind::Image` 的 dest：尖括号、标题已去掉）→ 知识库里的相对路径（`/` 分隔），
/// 照 Markdown 相对链接的读法：相对写法按笔记所在的文件夹（notes/）解析，`/` 开头按知识库根；`..` 可以走到 notes 外，
/// 但不能走出知识库。认 `%20` 这类转义。网址（http:、data: ……）不是知识库里的文件，Windows 保留设备名不是文件，都是 None。
pub fn path(dest: &str) -> Option<String> {
    let raw = unescape(dest.trim());
    if raw.contains(':') {
        return None;
    }
    let (base, rel) = match raw.strip_prefix('/') {
        Some(r) => (vec![], r),
        None => (vec![NOTES_DIR], raw.as_str()),
    };
    let mut parts = base;
    for seg in rel.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s if reserved(s) => return None,
            s => parts.push(s),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Windows 的保留设备名（CON、NUL、COM1……，带不带扩展名都算）：当文件名打开会碰到设备而不是文件。
fn reserved(seg: &str) -> bool {
    let stem = seg.split('.').next().unwrap_or(seg).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// `%XX` → 那个字节（URL 的百分号转义，Markdown 里写空格常用 `%20`）；不成对的 `%` 原样留着。
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_like_markdown() {
        let p = |line: &str| match crate::markdown::parse(line).pop()?.kind {
            crate::markdown::Kind::Image { dest } => path(&dest),
            _ => None,
        };
        assert_eq!(p("![](cup.png)").as_deref(), Some("notes/cup.png"));
        assert_eq!(p("![杯子](img/cup.png \"早上\")").as_deref(), Some("notes/img/cup.png"));
        assert_eq!(p("![](</附件/我的 杯子.png>)").as_deref(), Some("附件/我的 杯子.png"));
        assert_eq!(p("![](../assets/my%20cup.jpg)").as_deref(), Some("assets/my cup.jpg"));
        assert_eq!(p("![](../../out.png)"), None);
        assert_eq!(p("![](https://example.com/a.png)"), None);
        assert_eq!(p("![](con.png)"), None);
        assert_eq!(p("![](img/COM3)"), None);
        assert_eq!(p("不是图"), None);
        assert_eq!(p(&line("我的 (1).png", "早上")).as_deref(), Some("files/我的 (1).png"));
        assert_eq!(attached("[书](<../files/书 1.pdf>)

![](../files/图.png)

![](../files/a.mp3) [网](https://x.com/a.pdf)"), vec!["files/书 1.pdf", "files/图.png"]);
    }
}
