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

/// CSV / TSV 解析结果：最多收 200 数据行 × 20 列做白板内嵌表格，同时记录真实行列数与是否超限。
pub struct Csv {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub total_cols: usize,
    pub truncated: bool,
}

/// 解析 CSV / TSV（带超限检测）：超 200 数据行或超 20 列时标 `truncated = true`，由调用方转存完整原文件并给出提示。
pub fn parse_csv_info(text: &str, sep: char) -> Csv {
    const MAX_ROWS: usize = 200;
    const MAX_COLS: usize = 20;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut total_rows = 0usize;
    let mut total_cols = 0usize;
    let mut chars = text.chars().peekable();
    let mut push_row = |r: &mut Vec<String>| {
        if r.iter().any(|c| !c.is_empty()) {
            total_rows += 1;
            total_cols = total_cols.max(r.len());
            if rows.len() <= MAX_ROWS {
                rows.push(std::mem::take(r));
            } else {
                r.clear();
            }
        } else {
            r.clear();
        }
    };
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
            push_row(&mut row);
        } else {
            cell.push(ch);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell.trim().to_string());
        push_row(&mut row);
    }
    if rows.is_empty() {
        return Csv { headers: vec!["列 1".into(), "列 2".into()], rows: vec![vec![String::new(), String::new()]], total_rows: 0, total_cols: 0, truncated: false };
    }
    let data_rows = total_rows.saturating_sub(1);
    let truncated = data_rows > MAX_ROWS || total_cols > MAX_COLS;
    let cols = total_cols.clamp(1, MAX_COLS);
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
    Csv { headers, rows, total_rows: data_rows, total_cols, truncated }
}

/// 解析 CSV / TSV 为（列头列表，数据行列表），支持引号包裹逗号/换行与 `""` 转义；最多收 200 行 × 20 列。
#[cfg(test)]
pub fn parse_csv(text: &str, sep: char) -> (Vec<String>, Vec<Vec<String>>) {
    let c = parse_csv_info(text, sep);
    (c.headers, c.rows)
}

/// 超限 CSV 转成笔记卡时的正文：说明真实行列数、附原文件链接、并附前几行 Markdown 表格预览（零丢数据）。
pub fn csv_overflow_note(name: &str, imported: &str, csv: &Csv) -> String {
    let label = name.replace(['[', ']'], " ");
    let mut out = format!(
        "> 表格共 {} 行 × {} 列，超出白板内嵌表格上限（200 行 × 20 列），已完整保存原文件。\n\n[{}](<../{}/{}>)\n",
        csv.total_rows,
        csv.total_cols,
        label.trim(),
        media::FILES_DIR,
        imported,
    );
    let esc = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    if !csv.headers.is_empty() {
        out.push('\n');
        out.push_str("| ");
        out.push_str(&csv.headers.iter().map(|h| esc(h)).collect::<Vec<_>>().join(" | "));
        out.push_str(" |\n| ");
        out.push_str(&vec!["---"; csv.headers.len()].join(" | "));
        out.push_str(" |\n");
        for row in csv.rows.iter().take(20) {
            out.push_str("| ");
            out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(" | "));
            out.push_str(" |\n");
        }
    }
    out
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

    #[test]
    fn csv_overflow_flags_truncation_and_builds_note() {
        let mut big = String::from("列1,列2\n");
        for i in 0..205 {
            big.push_str(&format!("行{i},值{i}\n"));
        }
        let info = parse_csv_info(&big, ',');
        assert!(info.truncated);
        assert_eq!(info.total_rows, 205);
        assert_eq!(info.total_cols, 2);
        let note = csv_overflow_note("大表[1].csv", "big.csv", &info);
        assert!(note.contains("205 行 × 2 列"));
        assert!(note.contains("[大表 1 .csv](<../files/big.csv>)"));
        assert!(note.contains("| 列1 | 列2 |"));
    }
}
