//! 文件放上白板在命令线程上的那一半（界面那一半是 drop_in.rs）：每个文件认成一样东西，拼成一个 batch（一次撤销）。
//! - 图片、音频、视频 → 照片、录音、视频卡（`attach`）；
//! - CSV / TSV → 表格组件；超过内嵌上限的整份存进 files/，卡上附前几行；
//! - Markdown、文本 → 和批量导入同一套内容处理（`kb_import::bring`），只是放在鼠标处；
//!   库里已有同一篇就把那一张放过来，已经在这块白板上就不再摆一张，告诉界面跳过去；
//! - PDF 和别的 → 存进 files/，一张带链接的卡。

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use kb_domain::{
    Id, Import, Snapshot, Store,
    media::{self, Media},
};
use kb_theme::Theme;
use serde_json::{json, Value};


/// 放到哪：at 是世界坐标；here 是眼前所在的框（None = 根空间）；into 是鼠标落在的框。
pub struct Spot {
    pub at: [f64; 2],
    pub here: Option<Id>,
    pub into: Option<Id>,
}

/// 准备放上白板的一个附件条目（读完文件后交给命令 `place_items` 摆；字段和它的参数一一对应）。
enum AttachItem {
    Media { file: PathBuf, size: [f64; 2] },
    Note { title: String, body: String, kind: Option<&'static str>, width: f64 },
    Sheet { title: String, headers: Vec<String>, rows: Vec<Vec<String>>, width: f64 },
    /// 过了导入管线的一张卡（`kb_import::bring`）：先交它的步骤（新建、补来源记录；库里原样已有的没有步骤），再摆上来。
    Card { steps: Vec<Value>, node: Id, width: f64 },
}

impl AttachItem {
    /// 命令 `place_items` 的条目参数（`type` 标明种类）。
    fn args(&self) -> Value {
        match self {
            Self::Media { file, size } => json!({ "type": "media", "file": file, "size": size }),
            Self::Note { title, body, kind, width } => json!({ "type": "note", "title": title, "body": body, "kind": kind, "width": width }),
            Self::Sheet { title, headers, rows, width } => json!({ "type": "sheet", "title": title, "headers": headers, "rows": rows, "width": width }),
            Self::Card { steps, node, width } => json!({ "type": "card", "steps": steps, "node": node, "width": width }),
        }
    }
}

#[derive(Default)]
pub struct Plan {
    /// 命令 `place_items` 的参数（条目、落点）；None = 没什么要写。
    pub place: Option<Value>,
    /// 这块白板上本来就有的那一张（实例）：只有它、没摆新东西时界面跳过去。
    pub found: Option<Id>,
    /// 读不了、放不进的文件数。
    pub unread: usize,
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn is_text(name: &str) -> bool {
    kb_import::is_text(name)
}

pub fn plan(store: &dyn Store, snap: &Snapshot, space: &kb_command::SpaceSettings, files: Vec<PathBuf>, spot: &Spot, theme: &Theme) -> Plan {
    let card_w = f64::from(theme.look(kb_theme::Lod::Card, "note", &[], None, None, &[]).style.size[0]);
    let name_of = |f: &Path| f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // 笔记先一起过一遍导入管线（同一份判重索引），下面按原来的顺序摆。
    let texts: Vec<PathBuf> = files.iter().filter(|f| is_text(&name_of(f))).cloned().collect();
    let mut brought = if texts.is_empty() { Vec::new() } else { kb_import::bring(store, &texts) }.into_iter();
    let mut out = Plan::default();
    let mut items = Vec::with_capacity(files.len());
    // 只补来源记录、不摆新实例的步骤：排在最后，不打乱前面 "$N" 的序号。
    let mut extra = Vec::new();
    let mut placing = HashSet::new();
    let region = {
        let start = kb_layout::space::Spaces::of(snap, space.geometry()).convert(spot.here, spot.into, spot.at);
        snap.region_at(None, start).or_else(|| snap.region_named(&space.default_board).map(|r| r.id))
    };
    for f in files {
        let name = name_of(&f);
        if name.is_empty() {
            continue;
        }
        let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| name.clone());
        let ext = extension(&name);
        let item = if let Some(m) = Media::of(&name) {
            let size = crate::drop_in::size(theme, &f, m);
            Some(AttachItem::Media { file: f, size })
        } else if ext == "csv" || ext == "tsv" {
            sheet(store, &f, &name, stem, if ext == "tsv" { '\t' } else { ',' }, card_w)
        } else if is_text(&name) {
            match brought.next().flatten() {
                Some(card) => {
                    let here = snap.instances.iter().find(|i| {
                        i.node == card.id
                            && match spot.into {
                                Some(frame) => i.parent == Some(frame),
                                None => i.parent.is_none() && Some(i.region) == region,
                            }
                    });
                    if let Some(i) = here {
                        out.found.get_or_insert(i.id);
                        extra.extend(card.steps);
                        continue;
                    }
                    if !placing.insert(card.id) {
                        extra.extend(card.steps);
                        continue;
                    }
                    Some(AttachItem::Card { steps: card.steps, node: card.id, width: card_w })
                }
                None => None,
            }
        } else {
            match store.import_file(Import::Path(&f)) {
                Ok(imported) => {
                    let kind = (ext == "pdf" || ext == "epub").then_some("source");
                    let label = name.replace(['[', ']'], " ");
                    let body = format!("[{}](<../{}/{imported}>)\n", label.trim(), media::FILES_DIR);
                    Some(AttachItem::Note { title: stem, body, kind, width: card_w })
                }
                Err(e) => {
                    eprintln!("导入附件 {name} 失败：{e}");
                    None
                }
            }
        };
        match item {
            Some(item) => items.push(item),
            None => out.unread += 1,
        }
    }
    if !items.is_empty() {
        out.found = None;
    }
    if !items.is_empty() || !extra.is_empty() {
        out.place = Some(json!({ "items": items.iter().map(AttachItem::args).collect::<Vec<_>>(), "at": spot.at, "here": spot.here, "into": spot.into, "extra": extra }));
    }
    out
}

fn sheet(store: &dyn Store, file: &Path, name: &str, title: String, sep: char, card_w: f64) -> Option<AttachItem> {
    let bytes = std::fs::read(file).inspect_err(|e| eprintln!("读不了表格文件 {name}：{e}")).ok()?;
    let csv = parse_csv(&String::from_utf8_lossy(&bytes), sep);
    if !csv.truncated {
        return Some(AttachItem::Sheet { title, headers: csv.headers, rows: csv.rows, width: card_w * 2.0 });
    }
    let imported = store.import_file(Import::Path(file)).inspect_err(|e| eprintln!("导入超大表格 {name} 失败：{e}")).ok()?;
    let body = overflow_note(name, &imported, &csv);
    Some(AttachItem::Note { title, body, kind: Some("source"), width: card_w })
}

/// CSV / TSV 解析结果：最多收 200 数据行 × 20 列做白板内嵌表格，同时记录真实行列数与是否超限。
struct Csv {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    total_rows: usize,
    total_cols: usize,
    truncated: bool,
}

/// 支持引号包裹逗号、换行与 `""` 转义；超 200 数据行或超 20 列时标 `truncated`，由调用方转存完整原文件。
fn parse_csv(text: &str, sep: char) -> Csv {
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

/// 超限 CSV 转成笔记卡时的正文：说明真实行列数、附原文件链接、并附前几行 Markdown 表格预览（零丢数据）。
fn overflow_note(name: &str, imported: &str, csv: &Csv) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parses_quotes_and_headers() {
        let c = parse_csv("\u{feff}名称,备注,数量\r\n\"苹果, 红\",甜,3\r\n香蕉,\"带\"\"引号\"\"\",5\n", ',');
        assert_eq!(c.headers, vec!["名称", "备注", "数量"]);
        assert_eq!(c.rows, vec![vec!["苹果, 红", "甜", "3"], vec!["香蕉", "带\"引号\"", "5"]]);
    }

    #[test]
    fn csv_overflow_flags_truncation_and_builds_note() {
        let mut big = String::from("列1,列2\n");
        for i in 0..205 {
            big.push_str(&format!("行{i},值{i}\n"));
        }
        let info = parse_csv(&big, ',');
        assert!(info.truncated);
        assert_eq!(info.total_rows, 205);
        assert_eq!(info.total_cols, 2);
        let note = overflow_note("大表[1].csv", "big.csv", &info);
        assert!(note.contains("205 行 × 2 列"));
        assert!(note.contains("[大表 1 .csv](<../files/big.csv>)"));
        assert!(note.contains("| 列1 | 列2 |"));
    }
}
