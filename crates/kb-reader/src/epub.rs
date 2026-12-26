//! 纯 Rust 的 EPUB 2/3 解析与示例书生成：读取容器、OPF 元数据/清单/书脊、封面图、NCX/Nav 目录与章节正文块。

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::Path,
};

use image::{ImageFormat, Rgb, RgbImage};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

/// 解析后的 EPUB 电子书结构（元数据、封面标记、按书脊排序的章节、目录树）。
#[derive(Clone, Debug, PartialEq)]
pub struct EpubBook {
    pub title: Option<String>,
    pub author: Option<String>,
    pub has_cover: bool,
    pub chapters: Vec<EpubChapter>,
    pub toc: Vec<EpubToc>,
}

/// EPUB 书脊里的一章。
#[derive(Clone, Debug, PartialEq)]
pub struct EpubChapter {
    pub index: usize,
    pub title: Option<String>,
    pub href: String,
    pub blocks: Vec<EpubBlock>,
}

/// 章节正文块：按块顺序保留语义与标准 EPUB CFI。
#[derive(Clone, Debug, PartialEq)]
pub enum EpubBlock {
    Heading { level: u8, text: String, cfi: String },
    Paragraph { text: String, cfi: String },
    Quote { text: String, cfi: String },
    Code { text: String, cfi: String },
    ListItem { text: String, cfi: String },
}

/// EPUB 目录条目（`level` 从 1 起：1 为顶层章节，2 为子节；`chapter` 为 `EpubBook::chapters` 下标）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpubToc {
    pub title: String,
    pub level: u32,
    pub chapter: usize,
}

/// 打开并解析一本 `.epub` 文件，返回书结构与（若存在且可解码的）内嵌封面原始字节。
pub fn open(path: &Path) -> Result<(EpubBook, Option<Vec<u8>>), String> {
    let mut archive = ZipBook::open(path)?;
    let container_bytes = archive.read_entry("META-INF/container.xml")?;
    let opf_raw = parse_container(&decode_text(&container_bytes))?;
    let opf_path = resolve_href("", &opf_raw);
    let opf_dir = parent_dir(&opf_path).to_string();

    let opf_bytes = archive.read_entry(&opf_path)?;
    let opf = parse_opf(&decode_text(&opf_bytes), &opf_dir);

    let cover = find_cover(&mut archive, &opf);
    let has_cover = cover.is_some();

    let mut chapters = Vec::new();
    for (spine_idx, sref) in opf.spine.iter().enumerate() {
        let Some(&idx) = opf.by_id.get(&sref.idref) else { continue };
        let item = &opf.manifest[idx];
        if !is_readable_xhtml(item) {
            continue;
        }
        let Ok(bytes) = archive.read_entry(&item.href) else { continue };
        let (head_title, blocks) = parse_chapter(&decode_text(&bytes), spine_idx);
        if sref.linear.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("no")) && blocks.is_empty() {
            continue;
        }
        let title = blocks.iter().find_map(|b| match b {
            EpubBlock::Heading { text, .. } if !text.is_empty() => Some(text.clone()),
            _ => None,
        }).or(head_title);
        chapters.push(EpubChapter { index: chapters.len(), title, href: item.href.clone(), blocks });
    }

    let mut toc = parse_nav_toc(&mut archive, &opf, &chapters);
    if toc.is_empty() {
        toc = parse_ncx_toc(&mut archive, &opf, &chapters);
    }
    if toc.is_empty() {
        toc = synthesize_toc(&chapters);
    }

    Ok((
        EpubBook {
            title: opf.title,
            author: opf.author,
            has_cover,
            chapters,
            toc,
        },
        cover,
    ))
}

/// 生成一本结构规范、包含 3 章丰富中文内容的测试 / 示例 EPUB 文件（可选生成内嵌 PNG 封面）。
pub fn write_sample_epub(path: &Path, title: &str, author: &str, cover_rgb: Option<[u8; 3]>) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("建文件夹失败：{e}"))?;
    }
    let file = File::create(path).map_err(|e| format!("建 EPUB 文件失败：{e}"))?;
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // EPUB 规范要求 mimetype 为第一个条目且不压缩。
    zip.start_file("mimetype", stored).map_err(zip_err)?;
    zip.write_all(b"application/epub+zip").map_err(zip_err)?;

    let mut write_entry = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, deflated).map_err(zip_err)?;
        zip.write_all(bytes).map_err(zip_err)
    };

    let container = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;
    write_entry("META-INF/container.xml", container.as_bytes())?;

    let cover_meta = if cover_rgb.is_some() {
        "    <meta name=\"cover\" content=\"cover-img\"/>\n"
    } else {
        ""
    };
    let cover_item = if cover_rgb.is_some() {
        "    <item id=\"cover-img\" href=\"cover.png\" media-type=\"image/png\" properties=\"cover-image\"/>\n"
    } else {
        ""
    };

    if let Some(rgb) = cover_rgb {
        let png = encode_cover_png(rgb)?;
        write_entry("OEBPS/cover.png", &png)?;
    }

    let esc_title = escape_xml(title);
    let esc_author = escape_xml(author);
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<package xmlns=\"http://www.idpf.org/2007/opf\" unique-identifier=\"bookid\" version=\"2.0\">\n\
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:opf=\"http://www.idpf.org/2007/opf\">\n\
    <dc:title>{esc_title}</dc:title>\n\
    <dc:creator>{esc_author}</dc:creator>\n\
    <dc:language>zh-CN</dc:language>\n\
    <dc:identifier id=\"bookid\">urn:uuid:00000000-0000-0000-0000-000000000001</dc:identifier>\n\
{cover_meta}  </metadata>\n\
  <manifest>\n\
    <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n\
{cover_item}    <item id=\"ch1\" href=\"ch1.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
    <item id=\"ch2\" href=\"ch2.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
    <item id=\"ch3\" href=\"ch3.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
  </manifest>\n\
  <spine toc=\"ncx\">\n\
    <itemref idref=\"ch1\"/>\n\
    <itemref idref=\"ch2\"/>\n\
    <itemref idref=\"ch3\"/>\n\
  </spine>\n\
</package>\n"
    );
    write_entry("OEBPS/content.opf", opf.as_bytes())?;

    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n\
  <head><meta name=\"dtb:uid\" content=\"urn:uuid:00000000-0000-0000-0000-000000000001\"/></head>\n\
  <docTitle><text>{esc_title}</text></docTitle>\n\
  <navMap>\n\
    <navPoint id=\"np-1\" playOrder=\"1\">\n\
      <navLabel><text>第一章：卡片与空间</text></navLabel>\n\
      <content src=\"ch1.xhtml\"/>\n\
    </navPoint>\n\
    <navPoint id=\"np-2\" playOrder=\"2\">\n\
      <navLabel><text>第二章：阅读与摘录</text></navLabel>\n\
      <content src=\"ch2.xhtml\"/>\n\
    </navPoint>\n\
    <navPoint id=\"np-3\" playOrder=\"3\">\n\
      <navLabel><text>第三章：记忆与回响</text></navLabel>\n\
      <content src=\"ch3.xhtml\"/>\n\
    </navPoint>\n\
  </navMap>\n\
</ncx>\n"
    );
    write_entry("OEBPS/toc.ncx", ncx.as_bytes())?;

    let ch1 = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"zh-CN\">\n\
<head><title>第一章：卡片与空间</title></head>\n\
<body>\n\
  <h1>第一章：卡片与空间</h1>\n\
  <p>知识不是线性的清单，而是&ldquo;可生长的空间网络&rdquo;&mdash;&mdash;每一张卡片都可以落在画布上。</p>\n\
  <h2>核心原则</h2>\n\
  <blockquote><p>先记录真实的想法，再让结构从连接里长出来。</p></blockquote>\n\
  <ul>\n\
    <li>第一条：每张卡片只讲清一个念头</li>\n\
    <li>第二条：用空间距离表达亲疏远近</li>\n\
  </ul>\n\
</body>\n\
</html>\n";

    let ch2 = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"zh-CN\">\n\
<head><title>第二章：阅读与摘录</title></head>\n\
<body>\n\
  <h1>第二章：阅读与摘录</h1>\n\
  <p>在书页边缘划下记号时，重点不是&nbsp;复制原文，而是留下回到&#x4e2d;&#25991;语境的坐标。</p>\n\
  <h2>坐标示例</h2>\n\
  <pre><code>fn excerpt_cfi(spine: usize, block: usize) -&gt; String {\n    format!(\"epubcfi(/6/{}!/4/{})\", (spine + 1) * 2, (block + 1) * 2)\n}</code></pre>\n\
  <p>摘录卡自带出处链接，随时能跳回这一章这一段。</p>\n\
</body>\n\
</html>\n";

    let ch3 = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"zh-CN\">\n\
<head><title>第三章：记忆与回响</title></head>\n\
<body>\n\
  <h1>第三章：记忆与回响</h1>\n\
  <p>把阅读里亮起灵感的句子一键做成闪卡，第二天就能在复习队列里再遇。</p>\n\
  <blockquote>温故而知新<br/>可以为师矣</blockquote>\n\
  <ul>\n\
    <li>短问长答：书名作提示，原文作答案</li>\n\
    <li>挖空填空：保留上下文语境</li>\n\
  </ul>\n\
</body>\n\
</html>\n";

    write_entry("OEBPS/ch1.xhtml", ch1.as_bytes())?;
    write_entry("OEBPS/ch2.xhtml", ch2.as_bytes())?;
    write_entry("OEBPS/ch3.xhtml", ch3.as_bytes())?;

    zip.finish().map_err(zip_err)?;
    Ok(())
}

fn encode_cover_png(rgb: [u8; 3]) -> Result<Vec<u8>, String> {
    let (w, h) = (360u32, 512u32);
    let spine = [rgb[0].saturating_sub(24), rgb[1].saturating_sub(24), rgb[2].saturating_sub(24)];
    let band = [rgb[0].saturating_add(28), rgb[1].saturating_add(28), rgb[2].saturating_add(28)];
    let img = RgbImage::from_fn(w, h, |x, y| {
        if x < 24 {
            Rgb(spine)
        } else if (96..140).contains(&y) && x > 48 && x < w - 36 {
            Rgb(band)
        } else {
            Rgb(rgb)
        }
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| format!("封面 PNG 编码失败：{e}"))?;
    Ok(out)
}

fn zip_err(e: impl std::fmt::Display) -> String {
    format!("写 EPUB 失败：{e}")
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

// ---- ZIP 访问与路径归一化 ----

struct ZipBook {
    archive: ZipArchive<File>,
    exact: HashMap<String, usize>,
    norm: HashMap<String, usize>,
    lower: HashMap<String, usize>,
}

impl ZipBook {
    fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("打不开 EPUB：{e}"))?;
        let archive = ZipArchive::new(file).map_err(|e| format!("EPUB 压缩包损坏：{e}"))?;
        let mut exact = HashMap::new();
        let mut norm = HashMap::new();
        let mut lower = HashMap::new();
        let names: Vec<(usize, String)> = archive
            .file_names()
            .enumerate()
            .filter_map(|(i, r)| Some((i, r.ok()?.into_owned())))
            .collect();
        for (i, name) in names {
            exact.entry(name.clone()).or_insert(i);
            let n = normalize_path(&percent_decode(&name));
            norm.entry(n.clone()).or_insert(i);
            lower.entry(n.to_ascii_lowercase()).or_insert(i);
        }
        Ok(Self { archive, exact, norm, lower })
    }

    fn read_entry(&mut self, target: &str) -> Result<Vec<u8>, String> {
        let decoded = normalize_path(&percent_decode(target));
        let plain_norm = normalize_path(target);
        let idx = self
            .exact
            .get(target)
            .or_else(|| self.norm.get(&plain_norm))
            .or_else(|| self.norm.get(&decoded))
            .or_else(|| self.lower.get(&decoded.to_ascii_lowercase()))
            .copied()
            .ok_or_else(|| format!("EPUB 里找不到 {target}"))?;
        let mut entry = self.archive.by_index(idx).map_err(|e| format!("读 EPUB 条目 {target} 失败：{e}"))?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| format!("读 EPUB 条目 {target} 失败：{e}"))?;
        Ok(buf)
    }
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn strip_fragment(href: &str) -> &str {
    href.split('#').next().unwrap_or(href)
}

fn resolve_href(base_dir: &str, raw_href: &str) -> String {
    let clean = strip_fragment(raw_href.trim());
    let decoded = percent_decode(clean);
    if decoded.starts_with(['/', '\\']) || base_dir.is_empty() {
        normalize_path(&decoded)
    } else {
        normalize_path(&format!("{base_dir}/{decoded}"))
    }
}

fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn percent_decode(s: &str) -> String {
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

fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

// ---- XML / XHTML 词法扫描与实体解码 ----

enum XmlToken<'a> {
    Start { name: &'a str, attrs: Vec<(&'a str, String)>, self_closing: bool },
    End { name: &'a str },
    Text(&'a str),
    CData(&'a str),
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

fn attr<'a>(attrs: &'a [(&str, String)], want: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(want))
        .or_else(|| attrs.iter().find(|(k, _)| local_name(k).eq_ignore_ascii_case(want)))
        .map(|(_, v)| v.as_str())
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        local_name(tag).to_ascii_lowercase().as_str(),
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn tokenize(src: &str) -> Vec<XmlToken<'_>> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let Some(rel_lt) = src[i..].find('<') else {
            if !src[i..].is_empty() {
                out.push(XmlToken::Text(&src[i..]));
            }
            break;
        };
        if rel_lt > 0 {
            out.push(XmlToken::Text(&src[i..i + rel_lt]));
            i += rel_lt;
        }
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            match rest[4..].find("-->") {
                Some(end) => i += 4 + end + 3,
                None => break,
            }
        } else if rest.starts_with("<![CDATA[") {
            match rest[9..].find("]]>") {
                Some(end) => {
                    out.push(XmlToken::CData(&rest[9..9 + end]));
                    i += 9 + end + 3;
                }
                None => {
                    out.push(XmlToken::CData(&rest[9..]));
                    break;
                }
            }
        } else if rest.starts_with("<?") {
            match rest[2..].find("?>") {
                Some(end) => i += 2 + end + 2,
                None => break,
            }
        } else if rest.starts_with("<!") {
            let end = scan_doctype_end(b, i + 2);
            i = end;
        } else if rest.starts_with("</") {
            match rest[2..].find('>') {
                Some(end) => {
                    let raw = rest[2..2 + end].trim();
                    let name = raw.split_whitespace().next().unwrap_or("");
                    if !name.is_empty() {
                        out.push(XmlToken::End { name });
                    }
                    i += 2 + end + 1;
                }
                None => break,
            }
        } else if let Some(gt) = scan_tag_end(b, i + 1) {
            let inside = &src[i + 1..gt];
            i = gt + 1;
            if let Some((name, attrs, self_closing)) = parse_start_tag(inside) {
                let raw_tag = local_name(name).to_ascii_lowercase();
                out.push(XmlToken::Start { name, attrs, self_closing });
                if !self_closing && (raw_tag == "script" || raw_tag == "style")
                    && let Some((end_start, end_after)) = find_raw_close(&src[i..], &raw_tag)
                {
                    if end_start > 0 {
                        out.push(XmlToken::Text(&src[i..i + end_start]));
                    }
                    out.push(XmlToken::End { name });
                    i += end_after;
                }
            }
        } else {
            out.push(XmlToken::Text(&src[i..]));
            break;
        }
    }
    out
}

fn scan_doctype_end(b: &[u8], mut pos: usize) -> usize {
    let mut quote: Option<u8> = None;
    let mut brackets = 0usize;
    while pos < b.len() {
        let ch = b[pos];
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
        } else {
            match ch {
                b'"' | b'\'' => quote = Some(ch),
                b'[' => brackets += 1,
                b']' => brackets = brackets.saturating_sub(1),
                b'>' if brackets == 0 => return pos + 1,
                _ => {}
            }
        }
        pos += 1;
    }
    b.len()
}

fn scan_tag_end(b: &[u8], mut pos: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    while pos < b.len() {
        let ch = b[pos];
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
        } else {
            match ch {
                b'"' | b'\'' => quote = Some(ch),
                b'>' => return Some(pos),
                _ => {}
            }
        }
        pos += 1;
    }
    None
}

fn find_raw_close(rest: &str, tag: &str) -> Option<(usize, usize)> {
    let b = rest.as_bytes();
    let mut pos = 0;
    while let Some(rel) = rest[pos..].find("</") {
        let start = pos + rel;
        let after = start + 2;
        if rest[after..].len() >= tag.len() && rest[after..after + tag.len()].eq_ignore_ascii_case(tag) {
            let tail = after + tag.len();
            if let Some(gt_rel) = rest[tail..].find('>')
                && rest[tail..tail + gt_rel].trim().is_empty()
            {
                return Some((start, tail + gt_rel + 1));
            }
        }
        pos = after.min(b.len());
    }
    None
}

fn parse_start_tag(inside: &str) -> Option<(&str, Vec<(&str, String)>, bool)> {
    let b = inside.as_bytes();
    let len = b.len();
    let mut pos = 0;
    while pos < len && b[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let name_start = pos;
    while pos < len && !b[pos].is_ascii_whitespace() && b[pos] != b'/' {
        pos += 1;
    }
    let name = &inside[name_start..pos];
    if name.is_empty() {
        return None;
    }
    let mut attrs = Vec::new();
    let mut self_closing = false;
    while pos < len {
        while pos < len && b[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= len {
            break;
        }
        if b[pos] == b'/' {
            self_closing = true;
            break;
        }
        let k_start = pos;
        while pos < len && !b[pos].is_ascii_whitespace() && b[pos] != b'=' && b[pos] != b'/' {
            pos += 1;
        }
        let k = &inside[k_start..pos];
        while pos < len && b[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let val = if pos < len && b[pos] == b'=' {
            pos += 1;
            while pos < len && b[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < len && (b[pos] == b'"' || b[pos] == b'\'') {
                let q = b[pos];
                pos += 1;
                let v_start = pos;
                while pos < len && b[pos] != q {
                    pos += 1;
                }
                let raw = &inside[v_start..pos];
                if pos < len {
                    pos += 1;
                }
                decode_entities(raw)
            } else {
                let v_start = pos;
                while pos < len && !b[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                let mut raw = &inside[v_start..pos];
                if let Some(stripped) = raw.strip_suffix('/') {
                    raw = stripped;
                    self_closing = true;
                }
                decode_entities(raw)
            }
        } else {
            String::new()
        };
        if !k.is_empty() {
            attrs.push((k, val));
        }
    }
    Some((name, attrs, self_closing))
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest[1..].find(';').filter(|&n| n > 0 && n <= 16) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..1 + semi];
        if let Some(ch) = decode_entity(entity) {
            out.push(ch);
            rest = &rest[1 + semi + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(ent: &str) -> Option<char> {
    if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16).ok().filter(|&n| n != 0).and_then(char::from_u32);
    }
    if let Some(dec) = ent.strip_prefix('#') {
        return dec.parse::<u32>().ok().filter(|&n| n != 0).and_then(char::from_u32);
    }
    match ent {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        "mdash" => Some('\u{2014}'),
        "ndash" => Some('\u{2013}'),
        "ldquo" => Some('\u{201C}'),
        "rdquo" => Some('\u{201D}'),
        "lsquo" => Some('\u{2018}'),
        "rsquo" => Some('\u{2019}'),
        "hellip" => Some('\u{2026}'),
        "copy" => Some('\u{00A9}'),
        "reg" => Some('\u{00AE}'),
        "trade" => Some('\u{2122}'),
        "times" => Some('\u{00D7}'),
        "divide" => Some('\u{00F7}'),
        "plusmn" => Some('\u{00B1}'),
        "deg" => Some('\u{00B0}'),
        "middot" => Some('\u{00B7}'),
        "bull" => Some('\u{2022}'),
        "laquo" => Some('\u{00AB}'),
        "raquo" => Some('\u{00BB}'),
        "ensp" => Some('\u{2002}'),
        "emsp" => Some('\u{2003}'),
        "thinsp" => Some('\u{2009}'),
        "prime" => Some('\u{2032}'),
        "Prime" => Some('\u{2033}'),
        "minus" => Some('\u{2212}'),
        _ => None,
    }
}

// ---- 容器与 OPF 解析 ----

fn parse_container(xml: &str) -> Result<String, String> {
    let mut fallback: Option<String> = None;
    for tok in tokenize(xml) {
        if let XmlToken::Start { name, attrs, .. } = tok
            && local_name(name).eq_ignore_ascii_case("rootfile")
            && let Some(fp) = attr(&attrs, "full-path").filter(|s| !s.trim().is_empty())
        {
            if attr(&attrs, "media-type").is_some_and(|m| m.eq_ignore_ascii_case("application/oebps-package+xml")) {
                return Ok(fp.trim().to_string());
            }
            if fallback.is_none() {
                fallback = Some(fp.trim().to_string());
            }
        }
    }
    fallback.ok_or_else(|| "container.xml 里找不到 OPF 路径".to_string())
}

struct ManifestItem {
    id: String,
    href: String,
    media_type: String,
    properties: Vec<String>,
}

struct SpineRef {
    idref: String,
    linear: Option<String>,
}

struct Opf {
    title: Option<String>,
    author: Option<String>,
    meta_cover_id: Option<String>,
    manifest: Vec<ManifestItem>,
    by_id: HashMap<String, usize>,
    spine: Vec<SpineRef>,
    spine_toc: Option<String>,
}

fn parse_opf(xml: &str, opf_dir: &str) -> Opf {
    let mut in_meta = false;
    let mut in_manifest = false;
    let mut in_spine = false;
    let mut capture: Option<(&'static str, String)> = None;
    let mut title: Option<String> = None;
    let mut creators: Vec<String> = Vec::new();
    let mut meta_cover_id: Option<String> = None;
    let mut manifest = Vec::new();
    let mut by_id = HashMap::new();
    let mut spine = Vec::new();
    let mut spine_toc: Option<String> = None;

    for tok in tokenize(xml) {
        match tok {
            XmlToken::Start { name, attrs, self_closing } => {
                let tag = local_name(name).to_ascii_lowercase();
                match tag.as_str() {
                    "metadata" if !self_closing => in_meta = true,
                    "manifest" if !self_closing => in_manifest = true,
                    "spine" => {
                        if let Some(t) = attr(&attrs, "toc").filter(|s| !s.trim().is_empty()) {
                            spine_toc = Some(t.trim().to_string());
                        }
                        if !self_closing {
                            in_spine = true;
                        }
                    }
                    "title" if in_meta && !self_closing => capture = Some(("title", String::new())),
                    "creator" if in_meta && !self_closing => capture = Some(("creator", String::new())),
                    "meta" if in_meta => {
                        if attr(&attrs, "name").is_some_and(|n| n.eq_ignore_ascii_case("cover"))
                            && let Some(c) = attr(&attrs, "content").filter(|s| !s.trim().is_empty())
                        {
                            meta_cover_id = Some(c.trim().to_string());
                        }
                    }
                    "item" if in_manifest => {
                        let id = attr(&attrs, "id").unwrap_or("").trim().to_string();
                        let raw_href = attr(&attrs, "href").unwrap_or("");
                        let media_type = attr(&attrs, "media-type").unwrap_or("").trim().to_string();
                        let properties = attr(&attrs, "properties")
                            .unwrap_or("")
                            .split_whitespace()
                            .map(str::to_string)
                            .collect();
                        if !id.is_empty() && !raw_href.trim().is_empty() {
                            let idx = manifest.len();
                            by_id.insert(id.clone(), idx);
                            manifest.push(ManifestItem {
                                id,
                                href: resolve_href(opf_dir, raw_href),
                                media_type,
                                properties,
                            });
                        }
                    }
                    "itemref" if in_spine => {
                        if let Some(idref) = attr(&attrs, "idref").filter(|s| !s.trim().is_empty()) {
                            let linear = attr(&attrs, "linear").map(|s| s.trim().to_string());
                            spine.push(SpineRef { idref: idref.trim().to_string(), linear });
                        }
                    }
                    _ => {}
                }
            }
            XmlToken::End { name } => {
                let tag = local_name(name).to_ascii_lowercase();
                if capture.as_ref().is_some_and(|(kind, _)| *kind == tag) {
                    let (kind, buf) = capture.take().expect("刚看过");
                    let clean = collapse_ws(&decode_entities(&buf));
                    if !clean.is_empty() {
                        if kind == "title" && title.is_none() {
                            title = Some(clean);
                        } else if kind == "creator" {
                            creators.push(clean);
                        }
                    }
                }
                match tag.as_str() {
                    "metadata" => in_meta = false,
                    "manifest" => in_manifest = false,
                    "spine" => in_spine = false,
                    _ => {}
                }
            }
            XmlToken::Text(t) | XmlToken::CData(t) => {
                if let Some((_, buf)) = capture.as_mut() {
                    buf.push_str(t);
                }
            }
        }
    }

    let author = (!creators.is_empty()).then(|| creators.join(", "));
    Opf { title, author, meta_cover_id, manifest, by_id, spine, spine_toc }
}

fn is_readable_xhtml(item: &ManifestItem) -> bool {
    let mt = item.media_type.to_ascii_lowercase();
    if matches!(mt.as_str(), "application/xhtml+xml" | "text/html" | "application/x-dtbook+xml") {
        return true;
    }
    let low = item.href.to_ascii_lowercase();
    low.ends_with(".xhtml") || low.ends_with(".html") || low.ends_with(".htm")
}

// ---- 封面定位与验证 ----

fn is_cover_image_mime(mime: &str, href: &str) -> bool {
    let mt = mime.to_ascii_lowercase();
    if matches!(mt.as_str(), "image/png" | "image/jpeg" | "image/jpg" | "image/bmp" | "image/gif") {
        return true;
    }
    let low = href.to_ascii_lowercase();
    low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".bmp") || low.ends_with(".gif")
}

fn try_load_cover(archive: &mut ZipBook, href: &str) -> Option<Vec<u8>> {
    let bytes = archive.read_entry(href).ok()?;
    image::load_from_memory(&bytes).is_ok().then_some(bytes)
}

fn find_cover(archive: &mut ZipBook, opf: &Opf) -> Option<Vec<u8>> {
    // 1. manifest 中带 properties="cover-image" 的图片项
    for item in &opf.manifest {
        if item.properties.iter().any(|p| p == "cover-image")
            && is_cover_image_mime(&item.media_type, &item.href)
            && let Some(bytes) = try_load_cover(archive, &item.href)
        {
            return Some(bytes);
        }
    }
    // 2. <meta name="cover" content="ID"/>：直接图片或 XHTML 封面包装页
    if let Some(cid) = &opf.meta_cover_id
        && let Some(&idx) = opf.by_id.get(cid)
    {
        let item = &opf.manifest[idx];
        if item.media_type.to_ascii_lowercase().starts_with("image/") || is_cover_image_mime(&item.media_type, &item.href) {
            if let Some(bytes) = try_load_cover(archive, &item.href) {
                return Some(bytes);
            }
        } else if is_readable_xhtml(item)
            && let Ok(html) = archive.read_entry(&item.href)
            && let Some(img_href) = extract_cover_img_from_xhtml(&decode_text(&html), parent_dir(&item.href))
            && let Some(bytes) = try_load_cover(archive, &img_href)
        {
            return Some(bytes);
        }
    }
    // 3. id 或 href 含 "cover" 的 PNG/JPEG
    for item in &opf.manifest {
        let mt = item.media_type.to_ascii_lowercase();
        let is_png_jpeg = matches!(mt.as_str(), "image/png" | "image/jpeg" | "image/jpg")
            || item.href.to_ascii_lowercase().ends_with(".png")
            || item.href.to_ascii_lowercase().ends_with(".jpg")
            || item.href.to_ascii_lowercase().ends_with(".jpeg");
        let looks_cover = item.id.to_ascii_lowercase().contains("cover") || item.href.to_ascii_lowercase().contains("cover");
        if is_png_jpeg && looks_cover
            && let Some(bytes) = try_load_cover(archive, &item.href)
        {
            return Some(bytes);
        }
    }
    None
}

fn extract_cover_img_from_xhtml(html: &str, base_dir: &str) -> Option<String> {
    for tok in tokenize(html) {
        if let XmlToken::Start { name, attrs, .. } = tok {
            let tag = local_name(name).to_ascii_lowercase();
            if tag == "img"
                && let Some(src) = attr(&attrs, "src").filter(|s| !s.trim().is_empty())
            {
                return Some(resolve_href(base_dir, src));
            }
            if tag == "image"
                && let Some(href) = attr(&attrs, "href").filter(|s| !s.trim().is_empty())
            {
                return Some(resolve_href(base_dir, href));
            }
        }
    }
    None
}

// ---- 章节 XHTML 块提取 ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeKind {
    Heading(u8),
    Paragraph,
    Quote,
    Code,
    ListItem,
    Container,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Heading(u8),
    Paragraph,
    Quote,
    Code,
    ListItem,
}

fn parse_chapter(html: &str, spine_idx: usize) -> (Option<String>, Vec<EpubBlock>) {
    let mut scopes: Vec<(String, ScopeKind)> = Vec::new();
    let mut skip_stack: Vec<String> = Vec::new();
    let mut in_head = false;
    let mut in_head_title = false;
    let mut head_title_buf = String::new();
    let mut head_title: Option<String> = None;

    let mut buf = String::new();
    let mut blocks: Vec<EpubBlock> = Vec::new();

    let flush = |buf: &mut String, scopes: &[(String, ScopeKind)], blocks: &mut Vec<EpubBlock>| {
        if buf.is_empty() {
            return;
        }
        let raw = std::mem::take(buf);
        let kind = effective_block_kind(scopes);
        let text = match kind {
            BlockKind::Code => clean_code(&raw),
            BlockKind::Quote => clean_quote(&raw),
            BlockKind::Heading(_) | BlockKind::Paragraph | BlockKind::ListItem => collapse_ws(&raw),
        };
        if text.is_empty() {
            return;
        }
        let cfi = format!("epubcfi(/6/{}!/4/{})", (spine_idx + 1) * 2, (blocks.len() + 1) * 2);
        let block = match kind {
            BlockKind::Heading(level) => EpubBlock::Heading { level, text, cfi },
            BlockKind::Paragraph => EpubBlock::Paragraph { text, cfi },
            BlockKind::Quote => EpubBlock::Quote { text, cfi },
            BlockKind::Code => EpubBlock::Code { text, cfi },
            BlockKind::ListItem => EpubBlock::ListItem { text, cfi },
        };
        blocks.push(block);
    };

    for tok in tokenize(html) {
        match tok {
            XmlToken::Start { name, self_closing, .. } => {
                let tag = local_name(name).to_ascii_lowercase();
                if tag == "head" {
                    if !self_closing {
                        in_head = true;
                        skip_stack.push(tag);
                    }
                    continue;
                }
                if in_head && tag == "title" && skip_stack.len() == 1 {
                    if !self_closing {
                        in_head_title = true;
                        head_title_buf.clear();
                    }
                    continue;
                }
                if matches!(tag.as_str(), "script" | "style" | "svg") {
                    if !self_closing && !is_void_html_tag(&tag) {
                        skip_stack.push(tag);
                    }
                    continue;
                }
                if !skip_stack.is_empty() {
                    continue;
                }
                if is_in_code(&scopes) {
                    if tag == "br" {
                        buf.push('\n');
                    }
                    continue;
                }
                if tag == "br" {
                    if is_in_quote(&scopes) {
                        buf.push('\n');
                    } else {
                        flush(&mut buf, &scopes, &mut blocks);
                    }
                    continue;
                }
                if is_void_html_tag(&tag) {
                    if tag == "hr" {
                        flush(&mut buf, &scopes, &mut blocks);
                    }
                    continue;
                }
                if let Some(sk) = scope_of_tag(&tag) {
                    flush(&mut buf, &scopes, &mut blocks);
                    if !self_closing {
                        scopes.push((tag, sk));
                    }
                } else if matches!(tag.as_str(), "ul" | "ol" | "table" | "tr" | "figure" | "header" | "footer" | "main" | "aside") {
                    flush(&mut buf, &scopes, &mut blocks);
                }
            }
            XmlToken::End { name } => {
                let tag = local_name(name).to_ascii_lowercase();
                if in_head_title && tag == "title" {
                    in_head_title = false;
                    let clean = collapse_ws(&decode_entities(&head_title_buf));
                    if !clean.is_empty() && head_title.is_none() {
                        head_title = Some(clean);
                    }
                    continue;
                }
                if let Some(pos) = skip_stack.iter().rposition(|t| t == &tag) {
                    if tag == "head" {
                        in_head = false;
                        in_head_title = false;
                    }
                    skip_stack.truncate(pos);
                    continue;
                }
                if !skip_stack.is_empty() {
                    continue;
                }
                if is_in_code(&scopes) {
                    if tag == "pre" {
                        flush(&mut buf, &scopes, &mut blocks);
                        if let Some(pos) = scopes.iter().rposition(|(t, _)| t == "pre") {
                            scopes.truncate(pos);
                        }
                    } else if matches!(tag.as_str(), "div" | "p") {
                        buf.push('\n');
                    }
                    continue;
                }
                if scope_of_tag(&tag).is_some() {
                    flush(&mut buf, &scopes, &mut blocks);
                    if let Some(pos) = scopes.iter().rposition(|(t, _)| t == &tag) {
                        scopes.truncate(pos);
                    }
                } else if matches!(tag.as_str(), "ul" | "ol" | "table" | "tr" | "figure" | "header" | "footer" | "main" | "aside" | "body") {
                    flush(&mut buf, &scopes, &mut blocks);
                }
            }
            XmlToken::Text(t) | XmlToken::CData(t) => {
                if in_head_title {
                    head_title_buf.push_str(t);
                    continue;
                }
                if !skip_stack.is_empty() {
                    continue;
                }
                let decoded = decode_entities(t);
                if is_in_code(&scopes) {
                    buf.push_str(&decoded.replace("\r\n", "\n").replace('\r', "\n"));
                } else {
                    for c in decoded.chars() {
                        if c.is_whitespace() {
                            buf.push(' ');
                        } else {
                            buf.push(c);
                        }
                    }
                }
            }
        }
    }
    flush(&mut buf, &scopes, &mut blocks);
    (head_title, blocks)
}

fn scope_of_tag(tag: &str) -> Option<ScopeKind> {
    match tag {
        "h1" => Some(ScopeKind::Heading(1)),
        "h2" => Some(ScopeKind::Heading(2)),
        "h3" => Some(ScopeKind::Heading(3)),
        "h4" => Some(ScopeKind::Heading(4)),
        "h5" => Some(ScopeKind::Heading(5)),
        "h6" => Some(ScopeKind::Heading(6)),
        "p" => Some(ScopeKind::Paragraph),
        "blockquote" => Some(ScopeKind::Quote),
        "pre" => Some(ScopeKind::Code),
        "li" => Some(ScopeKind::ListItem),
        "div" | "section" | "article" => Some(ScopeKind::Container),
        _ => None,
    }
}

fn is_in_code(scopes: &[(String, ScopeKind)]) -> bool {
    scopes.iter().any(|(_, k)| *k == ScopeKind::Code)
}

fn is_in_quote(scopes: &[(String, ScopeKind)]) -> bool {
    scopes.iter().any(|(_, k)| *k == ScopeKind::Quote)
}

fn effective_block_kind(scopes: &[(String, ScopeKind)]) -> BlockKind {
    for (_, k) in scopes.iter().rev() {
        if *k == ScopeKind::Code {
            return BlockKind::Code;
        }
    }
    for (_, k) in scopes.iter().rev() {
        if let ScopeKind::Heading(lvl) = *k {
            return BlockKind::Heading(lvl);
        }
    }
    for (_, k) in scopes.iter().rev() {
        if *k == ScopeKind::ListItem {
            return BlockKind::ListItem;
        }
    }
    for (_, k) in scopes.iter().rev() {
        if *k == ScopeKind::Quote {
            return BlockKind::Quote;
        }
    }
    BlockKind::Paragraph
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
    for c in s.chars() {
        if c.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(c);
            prev_ws = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn clean_quote(s: &str) -> String {
    let lines: Vec<String> = s
        .split('\n')
        .map(collapse_ws)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

fn clean_code(s: &str) -> String {
    let trimmed = s.trim_matches(|c| c == '\r' || c == '\n');
    if trimmed.trim().is_empty() {
        String::new()
    } else {
        trimmed.to_string()
    }
}

// ---- 目录解析（EPUB 3 Nav / EPUB 2 NCX / 章节标题合成） ----

fn chapter_for_href(chapters: &[EpubChapter], resolved: &str) -> Option<usize> {
    chapters
        .iter()
        .find(|c| c.href == resolved)
        .or_else(|| chapters.iter().find(|c| c.href.eq_ignore_ascii_case(resolved)))
        .map(|c| c.index)
}

struct NavLi {
    href: Option<String>,
    text: String,
    level: u32,
    emitted: bool,
}

fn parse_nav_toc(archive: &mut ZipBook, opf: &Opf, chapters: &[EpubChapter]) -> Vec<EpubToc> {
    let Some(nav_item) = opf.manifest.iter().find(|i| i.properties.iter().any(|p| p == "nav")) else {
        return Vec::new();
    };
    let Ok(bytes) = archive.read_entry(&nav_item.href) else {
        return Vec::new();
    };
    let html = decode_text(&bytes);
    let nav_dir = parent_dir(&nav_item.href);
    let tokens = tokenize(&html);

    let mut toc = extract_nav_from_tokens(&tokens, nav_dir, chapters, true);
    if toc.is_empty() {
        toc = extract_nav_from_tokens(&tokens, nav_dir, chapters, false);
    }
    toc
}

fn extract_nav_from_tokens(tokens: &[XmlToken<'_>], nav_dir: &str, chapters: &[EpubChapter], require_toc_type: bool) -> Vec<EpubToc> {
    let mut out = Vec::new();
    let mut in_nav = false;
    let mut nav_depth = 0usize;
    let mut ol_depth = 0u32;
    let mut li_stack: Vec<NavLi> = Vec::new();
    let mut in_anchor = false;

    let emit_li = |li: &mut NavLi, out: &mut Vec<EpubToc>| {
        if li.emitted {
            return;
        }
        li.emitted = true;
        let title = collapse_ws(&li.text);
        let Some(raw) = li.href.as_deref() else { return };
        let resolved = resolve_href(nav_dir, raw);
        if let Some(ch) = chapter_for_href(chapters, &resolved)
            && !title.is_empty()
        {
            out.push(EpubToc { title, level: li.level, chapter: ch });
        }
    };

    for tok in tokens {
        match tok {
            XmlToken::Start { name, attrs, self_closing } => {
                let tag = local_name(name).to_ascii_lowercase();
                if tag == "nav" && !self_closing {
                    if in_nav {
                        nav_depth += 1;
                    } else {
                        let is_toc = !require_toc_type
                            || attr(attrs, "type").is_some_and(|t| t.split_whitespace().any(|w| w.eq_ignore_ascii_case("toc")));
                        if is_toc {
                            in_nav = true;
                            nav_depth = 1;
                        }
                    }
                    continue;
                }
                if !in_nav {
                    continue;
                }
                match tag.as_str() {
                    "ol" | "ul" if !self_closing => {
                        if let Some(top) = li_stack.last_mut() {
                            emit_li(top, &mut out);
                        }
                        ol_depth += 1;
                    }
                    "li" if !self_closing => {
                        li_stack.push(NavLi { href: None, text: String::new(), level: ol_depth.max(1), emitted: false });
                    }
                    "a" if !self_closing => {
                        if let Some(top) = li_stack.last_mut()
                            && !top.emitted
                            && top.href.is_none()
                            && let Some(href) = attr(attrs, "href").filter(|s| !s.trim().is_empty())
                        {
                            top.href = Some(href.trim().to_string());
                            in_anchor = true;
                        }
                    }
                    _ => {}
                }
            }
            XmlToken::End { name } => {
                if !in_nav {
                    continue;
                }
                let tag = local_name(name).to_ascii_lowercase();
                match tag.as_str() {
                    "nav" => {
                        nav_depth = nav_depth.saturating_sub(1);
                        if nav_depth == 0 {
                            break;
                        }
                    }
                    "a" => {
                        in_anchor = false;
                        if let Some(top) = li_stack.last_mut() {
                            emit_li(top, &mut out);
                        }
                    }
                    "li" => {
                        if let Some(mut top) = li_stack.pop() {
                            emit_li(&mut top, &mut out);
                        }
                        in_anchor = false;
                    }
                    "ol" | "ul" => {
                        ol_depth = ol_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            XmlToken::Text(t) | XmlToken::CData(t) => {
                if in_nav && in_anchor
                    && let Some(top) = li_stack.last_mut()
                {
                    top.text.push_str(&decode_entities(t));
                }
            }
        }
    }
    out
}

struct NcxPoint {
    level: u32,
    label: String,
    src: Option<String>,
    emitted: bool,
}

fn parse_ncx_toc(archive: &mut ZipBook, opf: &Opf, chapters: &[EpubChapter]) -> Vec<EpubToc> {
    let ncx_item = opf
        .spine_toc
        .as_ref()
        .and_then(|id| opf.by_id.get(id).map(|&idx| &opf.manifest[idx]))
        .or_else(|| opf.manifest.iter().find(|i| i.media_type.eq_ignore_ascii_case("application/x-dtbncx+xml")));
    let Some(ncx_item) = ncx_item else {
        return Vec::new();
    };
    let Ok(bytes) = archive.read_entry(&ncx_item.href) else {
        return Vec::new();
    };
    let ncx_dir = parent_dir(&ncx_item.href);
    let xml = decode_text(&bytes);

    let mut out = Vec::new();
    let mut in_nav_map = false;
    let mut in_nav_label = false;
    let mut in_text = false;
    let mut points: Vec<NcxPoint> = Vec::new();

    let emit_point = |pt: &mut NcxPoint, out: &mut Vec<EpubToc>| {
        if pt.emitted {
            return;
        }
        pt.emitted = true;
        let title = collapse_ws(&decode_entities(&pt.label));
        let Some(raw) = pt.src.as_deref() else { return };
        let resolved = resolve_href(ncx_dir, raw);
        if let Some(ch) = chapter_for_href(chapters, &resolved)
            && !title.is_empty()
        {
            out.push(EpubToc { title, level: pt.level, chapter: ch });
        }
    };

    for tok in tokenize(&xml) {
        match tok {
            XmlToken::Start { name, attrs, self_closing } => {
                let tag = local_name(name).to_ascii_lowercase();
                match tag.as_str() {
                    "navmap" if !self_closing => in_nav_map = true,
                    "navpoint" if in_nav_map && !self_closing => {
                        if let Some(parent) = points.last_mut() {
                            emit_point(parent, &mut out);
                        }
                        points.push(NcxPoint {
                            level: points.len() as u32 + 1,
                            label: String::new(),
                            src: None,
                            emitted: false,
                        });
                    }
                    "navlabel" if in_nav_map && !self_closing => in_nav_label = true,
                    "text" if in_nav_label && !self_closing => in_text = true,
                    "content" if in_nav_map => {
                        if let Some(pt) = points.last_mut()
                            && pt.src.is_none()
                            && let Some(src) = attr(&attrs, "src").filter(|s| !s.trim().is_empty())
                        {
                            pt.src = Some(src.trim().to_string());
                        }
                    }
                    _ => {}
                }
            }
            XmlToken::End { name } => {
                let tag = local_name(name).to_ascii_lowercase();
                match tag.as_str() {
                    "navmap" => in_nav_map = false,
                    "text" => in_text = false,
                    "navlabel" => {
                        in_nav_label = false;
                        in_text = false;
                    }
                    "navpoint" => {
                        if let Some(mut pt) = points.pop() {
                            emit_point(&mut pt, &mut out);
                        }
                    }
                    _ => {}
                }
            }
            XmlToken::Text(t) | XmlToken::CData(t) => {
                if in_text
                    && let Some(pt) = points.last_mut()
                {
                    pt.label.push_str(t);
                }
            }
        }
    }
    out
}

fn synthesize_toc(chapters: &[EpubChapter]) -> Vec<EpubToc> {
    let mut out = Vec::new();
    for ch in chapters {
        for b in &ch.blocks {
            if let EpubBlock::Heading { level: l @ 1..=2, text, .. } = b {
                out.push(EpubToc {
                    title: text.clone(),
                    level: u32::from(*l),
                    chapter: ch.index,
                });
            }
        }
    }
    if out.is_empty() {
        for ch in chapters {
            if let Some(title) = ch.title.as_deref().filter(|t| !t.trim().is_empty()) {
                out.push(EpubToc { title: title.to_string(), level: 1, chapter: ch.index });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_epub(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kb-reader-epub-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("book.epub")
    }

    #[test]
    fn sample_epub_round_trips_metadata_blocks_cover_entities_and_toc() {
        let path = temp_epub("sample");
        write_sample_epub(&path, "卡片笔记法 & 实践", "彭诗迪", Some([48, 92, 144])).unwrap();

        let (book, cover) = open(&path).unwrap();
        assert_eq!(book.title.as_deref(), Some("卡片笔记法 & 实践"));
        assert_eq!(book.author.as_deref(), Some("彭诗迪"));
        assert!(book.has_cover);
        let cover_bytes = cover.expect("内嵌封面字节");
        let decoded = image::load_from_memory(&cover_bytes).expect("封面 PNG 可解码");
        assert_eq!((decoded.width(), decoded.height()), (360, 512));

        assert_eq!(book.chapters.len(), 3);
        assert_eq!(book.chapters[0].title.as_deref(), Some("第一章：卡片与空间"));
        assert!(matches!(
            &book.chapters[0].blocks[0],
            EpubBlock::Heading { level: 1, text, cfi } if text == "第一章：卡片与空间" && cfi == "epubcfi(/6/2!/4/2)"
        ));
        assert!(matches!(
            &book.chapters[0].blocks[1],
            EpubBlock::Paragraph { text, cfi } if text == "知识不是线性的清单，而是“可生长的空间网络”——每一张卡片都可以落在画布上。" && cfi == "epubcfi(/6/2!/4/4)"
        ));
        assert!(matches!(
            &book.chapters[0].blocks[3],
            EpubBlock::Quote { text, .. } if text == "先记录真实的想法，再让结构从连接里长出来。"
        ));
        assert!(matches!(
            &book.chapters[0].blocks[4],
            EpubBlock::ListItem { text, .. } if text == "第一条：每张卡片只讲清一个念头"
        ));

        // 第 2 章：代码块保留缩进换行 + 实体解码
        assert!(book.chapters[1].blocks.iter().any(|b| matches!(
            b,
            EpubBlock::Code { text, .. } if text.contains("-> String") && text.contains("\n    format!")
        )));
        assert!(book.chapters[1].blocks.iter().any(|b| matches!(
            b,
            EpubBlock::Paragraph { text, .. } if text.contains("不是 复制原文") && text.contains("中文语境")
        )));
        assert_eq!(
            decode_entities("&amp;&lt;&gt;&quot;&apos;&ndash;&lsquo;&rsquo;&mdash;&hellip;&copy;&#1234;&#x4e2d;"),
            "&<>\"'–‘’—…©\u{4d2}中"
        );

        // 第 3 章：<br/> 在 Quote 内保留为换行
        assert!(book.chapters[2].blocks.iter().any(|b| matches!(
            b,
            EpubBlock::Quote { text, cfi } if text == "温故而知新\n可以为师矣" && cfi == "epubcfi(/6/6!/4/6)"
        )));

        assert_eq!(
            book.toc,
            vec![
                EpubToc { title: "第一章：卡片与空间".into(), level: 1, chapter: 0 },
                EpubToc { title: "第二章：阅读与摘录".into(), level: 1, chapter: 1 },
                EpubToc { title: "第三章：记忆与回响".into(), level: 1, chapter: 2 },
            ]
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn sample_epub_without_cover_marks_has_cover_false() {
        let path = temp_epub("nocover");
        write_sample_epub(&path, "无封面之书", "作者甲", None).unwrap();
        let (book, cover) = open(&path).unwrap();
        assert!(!book.has_cover);
        assert!(cover.is_none());
        assert_eq!(book.chapters.len(), 3);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn epub3_nav_bom_relative_paths_xhtml_cover_and_heading_fallback() {
        let path = temp_epub("epub3");
        let file = File::create(&path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut add = |name: &str, bytes: &[u8]| {
            zip.start_file(name, opt).unwrap();
            zip.write_all(bytes).unwrap();
        };

        add(
            "META-INF/container.xml",
            b"<container><rootfiles><rootfile full-path='OEBPS/Sub/../content.opf'/></rootfiles></container>",
        );

        // 1x1 合法 PNG 封面
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(RgbImage::from_pixel(16, 20, Rgb([10, 20, 30])))
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        add("Images/my cover.png", &png);

        // XHTML 封面包装页 + <meta name="cover" content="cover-wrap"/>（属性反序、单引号）
        add(
            "OEBPS/Text/cover.xhtml",
            b"<html><head><title>Cover</title></head><body><img src='../../Images/my%20cover.png'/></body></html>",
        );

        // UTF-8 BOM + script/style/svg 过滤 + <head><title> 兜底章节标题 + div 直接正文
        let mut ch1 = vec![0xEF, 0xBB, 0xBF];
        ch1.extend_from_slice(
            "<html><head><title>兜底章名</title><style>.a{}</style><script>var s=\"<p>假段落</p>\";</script></head>\
<body><svg><text>SVG字不该出现</text></svg><div>第一句&copy;2026&hellip;&#1234;</div></body></html>"
                .as_bytes(),
        );
        add("OEBPS/Text/ch1.xhtml", &ch1);

        // EPUB 3 Nav，含片段锚点与嵌套列表
        add(
            "OEBPS/nav.xhtml",
            "<html xmlns:epub=\"http://www.idpf.org/2007/ops\"><body>\
<nav epub:type=\"toc\"><ol>\
  <li><a href=\"Text/ch1.xhtml#top\">第一章</a>\
    <ol><li><a href=\"Text/ch1.xhtml#sub\">1.1 小节</a></li></ol>\
  </li>\
</ol></nav></body></html>"
                .as_bytes(),
        );

        add(
            "OEBPS/content.opf",
            "<package><metadata>\
<dc:title>EPUB3 书</dc:title><dc:creator>乙</dc:creator>\
<meta content='cover-wrap' name='cover'/>\
</metadata><manifest>\
<item id='nav' href='nav.xhtml' media-type='application/xhtml+xml' properties='nav'/>\
<item id='cover-wrap' href='Text/cover.xhtml' media-type='application/xhtml+xml'/>\
<item id='cimg' href='../Images/my%20cover.png' media-type='image/png'/>\
<item id='ch1' href='Text/ch1.xhtml' media-type='application/xhtml+xml'/>\
</manifest><spine>\
<itemref idref='cover-wrap' linear='no'/>\
<itemref idref='ch1'/>\
</spine></package>"
                .as_bytes(),
        );
        zip.finish().unwrap();

        let (book, cover) = open(&path).unwrap();
        assert_eq!(book.title.as_deref(), Some("EPUB3 书"));
        assert_eq!(book.author.as_deref(), Some("乙"));
        assert!(book.has_cover);
        assert!(cover.is_some());
        // cover-wrap 是空的 linear="no" 包装页，应被跳过；只留 ch1
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title.as_deref(), Some("兜底章名"));
        assert_eq!(book.chapters[0].blocks.len(), 1);
        assert!(matches!(
            &book.chapters[0].blocks[0],
            EpubBlock::Paragraph { text, .. } if text == "第一句©2026…\u{4d2}"
        ));
        assert_eq!(
            book.toc,
            vec![
                EpubToc { title: "第一章".into(), level: 1, chapter: 0 },
                EpubToc { title: "1.1 小节".into(), level: 2, chapter: 0 },
            ]
        );

        // 无 TOC 时回落到 h1/h2 合成目录
        let path2 = temp_epub("syntoc");
        let f2 = File::create(&path2).unwrap();
        let mut z2 = ZipWriter::new(f2);
        z2.start_file("META-INF/container.xml", opt).unwrap();
        z2.write_all(b"<container><rootfiles><rootfile full-path=\"content.opf\"/></rootfiles></container>").unwrap();
        z2.start_file("content.opf", opt).unwrap();
        z2.write_all("<package><metadata><dc:title>无目录</dc:title></metadata><manifest><item id=\"c\" href=\"c.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"c\"/></spine></package>".as_bytes()).unwrap();
        z2.start_file("c.xhtml", opt).unwrap();
        z2.write_all("<html><body><h1>一</h1><h2>二</h2><h3>三</h3></body></html>".as_bytes()).unwrap();
        z2.finish().unwrap();

        let (b2, _) = open(&path2).unwrap();
        assert_eq!(
            b2.toc,
            vec![
                EpubToc { title: "一".into(), level: 1, chapter: 0 },
                EpubToc { title: "二".into(), level: 2, chapter: 0 },
            ]
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
        let _ = fs::remove_dir_all(path2.parent().unwrap());
    }
}
