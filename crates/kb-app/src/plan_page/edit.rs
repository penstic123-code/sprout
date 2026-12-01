//! 日程页就地写一项（design/views.md「日程页」）：新写的（点块里的空处、点块右上的＋）和点字改的，都是一张浮着的小纸里一行字，像在纸上直接打。
//! 这里只有状态、egui 那一趟（光标和打字）、和"写完了变成什么请求"；放在哪（块里的位置、卡的矩形）由 mod.rs 每帧给。
//! 键：回车存（新写的接着写下一项）；Esc 放弃新写的（改已有的 Esc 同别处单行框，按 `egui_layer::esc` 存）；空着的新项存 = 放弃；
//! 空着的已有项再按退格 = 删掉它。点到别处同回车存、不接着写。

use egui::{Color32, Id, Key, TextEdit};
use kb_domain::{prop, Id as NodeId};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use serde_json::json;

use crate::{egui_layer::{self, bare, focus_once, line_field}, ops::Request};

pub enum Target {
    /// 新写一项：写在哪一块里、离块左上角多远（屏幕像素）、写出来带的属性（块的 `fresh` 压上点的位置的落点）。
    New { block: NodeId, at: [f32; 2], props: Vec<(String, String)> },
    /// 改已有的一张卡的标题；was 是开始时的字（没改就不发）。
    Old { node: NodeId, was: String },
}

pub struct ItemEdit {
    pub target: Target,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去。
    fresh: bool,
}

/// 这一趟的结果。
pub enum Ending {
    Keep,
    /// 存；next = 接着写下一项（新项回车）。
    Save { next: bool },
    Cancel,
}

impl ItemEdit {
    pub fn new(target: Target) -> Self {
        let text = match &target {
            Target::Old { was, .. } => was.clone(),
            Target::New { .. } => String::new(),
        };
        Self { target, text, fresh: true }
    }

    /// 存成请求；空字、没改是 None。
    pub fn request(&self) -> Option<Request> {
        let title = self.text.trim();
        if title.is_empty() {
            return None;
        }
        match &self.target {
            Target::New { props, .. } => {
                let raw: Vec<String> = props.iter().map(|(k, v)| format!("{k}:{}", prop::text_raw(v))).collect();
                Some(Request::Act("create", json!({ "title": title, "props": raw.join("\n") })))
            }
            Target::Old { node, was } => (title != was).then(|| Request::Act("patch", json!({ "node": node, "title": title }))),
        }
    }

    /// 接着写下一项：清空字，纸往下挪一行（row = 一行高，屏幕像素）。
    pub fn next(&mut self, row: f32) {
        self.text.clear();
        self.fresh = true;
        if let Target::New { at, .. } = &mut self.target {
            at[1] += row;
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self.target, Target::New { .. })
    }
}

/// 纸里字的位置：左右各让出 padding（物理像素）。字由 kb-ui 铺（离屏截图里看得见），egui 那一趟只出光标和选区（同页名改名）。
pub fn text_rect(paper: Rect, theme: &Theme, dpr: f32) -> Rect {
    let pad = theme.ui_style("plan_item", &[]).padding * dpr;
    [paper[0] + pad, paper[1], paper[2] - pad, paper[3]]
}

/// egui 那一趟：光标打在 rect（物理像素，纸）里。
pub fn show(ctx: &egui::Context, e: &mut ItemEdit, rect: Rect, theme: &Theme, dpr: f32) -> Ending {
    let was_empty = e.text.is_empty();
    let resp = line_field(ctx, "plan-item-area", text_rect(rect, theme, dpr), theme, dpr, "plan_item", |ui, size| {
        ui.visuals_mut().override_text_color = Some(Color32::TRANSPARENT);
        ui.add_sized(size, bare(TextEdit::singleline(&mut e.text)).id(Id::unique("plan-item")))
    });
    // 刚进来那一帧焦点还没到手，回车 / 退格 / 失焦都不算（上一项的回车、点下去的那一下还在这一帧里）。
    let first = e.fresh;
    focus_once(&resp, &mut e.fresh);
    if first {
        return Ending::Keep;
    }
    let active = resp.has_focus() || resp.lost_focus();
    let key = |k| active && ctx.input(|i| i.key_pressed(k));
    if let Some(how) = egui_layer::esc_focused(ctx, active) {
        // 新写的 Esc = 存（空字 `request` 本来就不存，等于放弃，和点到外面一致）；改已有的按全程序的 Esc 规则。
        return if e.is_new() || matches!(how, egui_layer::Ending::Commit) { Ending::Save { next: false } } else { Ending::Cancel };
    }
    if key(Key::Enter) {
        return Ending::Save { next: false };
    }
    if key(Key::Backspace) && was_empty && e.is_new() {
        return Ending::Cancel;
    }
    if resp.lost_focus() { Ending::Save { next: false } } else { Ending::Keep }
}
