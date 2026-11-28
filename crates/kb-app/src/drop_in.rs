//! 文件放上白板：工具条「附件」钮选来的、从资源管理器拖进来的（winit `DroppedFile`）、粘贴回来的（ops.rs `Reply::Pasted`），都走这一个入口。
//! 落在鼠标处（按钮选来的落在白板正中），鼠标在框里就进那个框（canvas.rs `drop_target`）；几个文件往右依次排开（命令线程排，ops.rs）。
//! 支持直接放上当前白板：
//! - 图片 / 音频 / 视频 → 照片 / 录音 / 视频卡（`attach`）；
//! - CSV / TSV → 可编辑表格组件（`update_sheet`）；
//! - Markdown / TXT → 笔记卡（`create` + `place`）；
//! - PDF 及其他附件 → 复制进 `files/` 并生成带链接的卡片（PDF 为 `source`），直接落在当前白板。
//! 拖进来的是文件夹、或有别的盖层页盖着白板时，整批走收集盒批量导入（`Request::Import`）。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_domain::media::{self, Media};
use kb_scene::fit;
use kb_theme::{Lod, Theme};

use crate::{board_page::BoardPage, ops::Request, page::{Cx, Opens}};

/// 这批文件松手后是导入收集盒（真）还是直接放到当前白板上（假）。
/// 有别的页盖着白板、或里面包含文件夹时整批导入收集盒；否则（单个或多个具体文件对着白板）直接放上当前白板。
pub fn imports(files: &[PathBuf], covered: bool) -> bool {
    covered || files.iter().any(|f| f.is_dir())
}

/// 一个媒体文件放上白板时的实例尺寸（世界单位）。
pub fn size(theme: &Theme, file: &Path, m: Media) -> [f64; 2] {
    let kind = m.kind();
    let name = file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let aspect = (m == Media::Image).then(|| image::image_dimensions(file).inspect_err(|e| eprintln!("读不出 {name} 的尺寸：{e}")).ok()).flatten();
    match aspect {
        Some((w, h)) => {
            let width = fit::width(theme, kind);
            let stem = file.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
            [width, fit::height(theme, kind, &stem, &media::line(&name, ""), width, Some(w as f64 / h.max(1) as f64))]
        }
        None => theme.look(Lod::Card, kind, &[], None, None, &[]).style.size.map(f64::from),
    }
}

/// 解析 CSV / TSV 为（列头列表，数据行列表），支持引号包裹逗号/换行与 `""` 转义；最多收 200 行 × 20 列防止超大表卡顿。
pub fn parse_csv(text: &str, sep: char) -> (Vec<String>, Vec<Vec<String>>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cell.push(ch);
            }
        } else if ch == '"' && cell.is_empty() {
            in_quotes = true;
        } else if ch == sep {
            row.push(cell.trim().to_string());
            cell.clear();
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(cell.trim().to_string());
            cell.clear();
            if row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut row));
                if rows.len() >= 201 {
                    break;
                }
            } else {
                row.clear();
            }
        } else {
            cell.push(ch);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell.trim().to_string());
        if row.iter().any(|c| !c.is_empty()) && rows.len() < 201 {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return (vec!["列 1".into(), "列 2".into()], vec![vec![String::new(), String::new()]]);
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).clamp(1, 20);
    let mut headers = rows.remove(0);
    headers.truncate(cols);
    while headers.len() < cols {
        headers.push(format!("列 {}", headers.len() + 1));
    }
    for (i, h) in headers.iter_mut().enumerate() {
        if h.is_empty() {
            *h = format!("列 {}", i + 1);
        }
    }
    for r in &mut rows {
        r.truncate(cols);
        r.resize(cols, String::new());
    }
    (headers, rows)
}

/// 拆掉 Markdown 开头的 YAML frontmatter，取出可能写的 title 和正文。
pub fn split_md(raw: &str, fallback_title: &str) -> (String, String) {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw).replace("\r\n", "\n");
    let mut title = None::<String>;
    let body = if let Some(rest) = text.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        let fm = &rest[..end];
        for line in fm.lines() {
            if let Some(v) = line.trim().strip_prefix("title:") {
                let v = v.trim().trim_matches(['"', '\'']).trim();
                if !v.is_empty() {
                    title = Some(v.to_string());
                }
            }
        }
        rest[end + 4..].trim_start_matches('\n').to_string()
    } else {
        text
    };
    (title.unwrap_or_else(|| fallback_title.to_string()), body)
}

impl BoardPage {
    /// 把这些文件放到当前白板（鼠标处或白板正中）；沉浸编辑页开着时图片插进那张纸。
    pub fn drop_files(&mut self, cx: &mut Cx, files: Vec<PathBuf>, at_cursor: bool) {
        if files.is_empty() {
            return;
        }
        if self.page.zen() {
            let at = cx.live.as_deref().and_then(|l| l.cursor).filter(|_| at_cursor).map(|p| [p[0] as f32, p[1] as f32]);
            return self.page.insert(files, at);
        }
        if imports(&files, self.covers()) {
            cx.out.send(Request::Import(files));
            cx.open = Some(Opens::Inbox);
            return;
        }
        let area = self.board_area(cx);
        let into = if at_cursor { Self::drop_target(cx, &Default::default()) } else { None };
        let Some(l) = cx.live.as_deref() else { return };
        let screen = l.cursor.filter(|_| at_cursor).unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        let at = l.stage.view.to_world(screen);
        let here = l.stage.camera.here();
        cx.out.send(Request::Attach { files, at, here, into: into.or(here), theme: Arc::new(cx.theme.clone()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parses_quotes_and_headers() {
        let (h, rows) = parse_csv("\u{feff}名称,备注,数量\r\n\"苹果, 红\",甜,3\r\n香蕉,\"带\"\"引号\"\"\",5\n", ',');
        assert_eq!(h, vec!["名称", "备注", "数量"]);
        assert_eq!(rows, vec![vec!["苹果, 红", "甜", "3"], vec!["香蕉", "带\"引号\"", "5"]]);
    }

    #[test]
    fn md_strips_frontmatter() {
        let (t, b) = split_md("---\ntitle: \"测试笔记\"\ntags: [a]\n---\n\n正文内容", "file");
        assert_eq!((t.as_str(), b.as_str()), ("测试笔记", "正文内容"));
    }
}
