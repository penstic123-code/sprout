//! 摘录：命令参数（含目标白板和标注色）、触发摘录、书页上摘录标注的画法（高亮条 / 框）。


use kb_domain::Snapshot;
use kb_scene::draw::{Prim, Rect};
use kb_theme::{Rgba, Theme};
use serde_json::{Value, json};

use super::*;
use crate::ops::Request;

/// 摘录的 `quote` 在选中文字前后各多带几个字（书换版本时按原文找回位置，reading.md 第 3 节）。
pub(super) const CONTEXT: usize = 20;

/// MarginNote 风格摘录 / 荧光笔 / 画笔可选的 5 种主题色板名。
pub(super) const PALETTE: [&str; 5] = ["sun", "green", "sky", "coral", "violet"];

pub(super) fn palette_rgba(theme: &Theme, name: &str, fallback: Rgba) -> Rgba {
    if name.starts_with('#') && name.len() == 7 && name[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Rgba::parse(name).unwrap_or(fallback);
    }
    theme.family(name).and_then(|f| f.get("solid")).unwrap_or(fallback)
}

/// 「选中即摘」的扳机：开着、是文字选区（框区域要明确按摘）、至少 `PICK_MIN` 个字（单击、手滑的一两个字不算）。
pub(super) fn picks(on: bool, s: &Sel) -> bool {
    on && !s.cropped && s.text.chars().count() >= PICK_MIN
}

/// 手滑拖出的一两个字不触发（选中即摘）。
const PICK_MIN: usize = 2;

impl Reading {
    /// 构造 excerpt 命令参数（含目标白板、MarginNote 标注色，以及可选的一键制卡标记与 EPUB CFI）。
    pub(super) fn build_excerpt_args(&self, snap: &Snapshot, s: &Sel, flashcard: bool) -> Value {
        let mut args = json!({
            "book": self.book.id.to_string(),
            "rects": s.rects,
            "quote": s.quote,
            "color": self.excerpt_color,
        });
        if let Some(cfi) = &s.cfi {
            args["cfi"] = json!(cfi);
        } else {
            args["page"] = json!(s.page + 1);
        }
        if !s.cropped {
            args["text"] = json!(s.text);
        }
        if flashcard {
            args["flashcard"] = json!(true);
        }
        match &self.target {
            BoardTarget::Book => {
                args["board"] = json!("");
            }
            BoardTarget::Main => {
                let main_reg = snap
                    .region_named(&self.main_board)
                    .filter(|r| r.page.is_none() && r.id != kb_domain::shelf::ID)
                    .or_else(|| snap.regions.values().find(|r| r.page.is_none() && r.id != kb_domain::shelf::ID));
                if let Some(reg) = main_reg {
                    args["region"] = json!(reg.id);
                } else {
                    args["region"] = json!(kb_domain::board::main_name(snap));
                }
            }
            BoardTarget::Board { id, name } => match kb_domain::board::space(snap, *id) {
                Some((kb_domain::board::Space::Root(r), _)) => {
                    args["region"] = json!(r);
                }
                Some((kb_domain::board::Space::Frame { region, frame }, _)) => {
                    args["region"] = json!(region);
                    args["parent"] = json!(frame);
                }
                None => {
                    args["region"] = json!(name);
                }
            },
        }
        args
    }

    /// 执行摘录：文字摘录直接发 `Request::act("excerpt", ...)`，框选截图返回 `CropJob` 让文档线程裁高清 PNG。
    pub(super) fn trigger_excerpt(&mut self, snap: &Snapshot, open_note: bool) -> (Option<(Request, bool)>, Option<CropJob>) {
        self.trigger_excerpt_with(snap, open_note, false)
    }

    /// 执行摘录并可选同时制卡（`flashcard: true`）。
    pub(in crate::read_page) fn trigger_excerpt_with(&mut self, snap: &Snapshot, open_note: bool, flashcard: bool) -> (Option<(Request, bool)>, Option<CropJob>) {
        let Some(s) = self.sel.take() else { return (None, None) };
        let args = self.build_excerpt_args(snap, &s, flashcard);
        if s.cropped
            && !self.is_epub
            && let Some(&rect) = s.rects.first()
        {
            return (None, Some(CropJob { copy_intent: None, page: s.page, rect, args, open_note, tag: 0 }));
        }
        (Some((Request::act("excerpt", args), open_note)), None)
    }
}

/// MarginNote 风格文字摘录：半透明彩色高亮条 + 底部细彩线（回跳时按 p 从左到右平滑扫过）。
pub(super) fn color_highlight(items: &mut Vec<Prim>, theme: &Theme, col: Rgba, rows: &[Rect], p: f32, d: f32) {
    let [fill, line, width] = theme.ui.read.mark_line;
    let radius = theme.ui_style("read_mark", &[]).radius * d;
    let total: f32 = rows.iter().map(|s| (s[2] - s[0]).max(0.0)).sum();
    let mut left = total * p.clamp(0.0, 1.0);
    for s in rows {
        if left <= 0.0 {
            break;
        }
        let len = (s[2] - s[0]).max(0.0).min(left);
        left -= len;
        let r = [s[0], s[1], s[0] + len, s[3]];
        items.push(Prim::Fill { rect: r, radius, corner: 1.0, color: col.alpha(fill) });
        items.push(Prim::Line { points: vec![[r[0], r[3]], [r[2], r[3]]], color: col.alpha(line), width: width * d });
    }
}

/// 框选摘录：淡彩色填充加一圈柔影，不描边（回跳时填充亮一档）。数在主题 `[ui.read] mark_box`。
pub(super) fn color_box(items: &mut Vec<Prim>, theme: &Theme, col: Rgba, s: Rect, p: f32, d: f32) {
    let [rest, flash, blur, glow] = theme.ui.read.mark_box;
    let radius = theme.ui_style("read_tip", &[]).radius * d;
    items.push(Prim::Shadow { rect: s, radius, blur: blur * d, color: col.alpha(glow) });
    items.push(Prim::Fill { rect: s, radius, corner: 1.0, color: col.alpha(if p < 1.0 { flash } else { rest }) });
}
