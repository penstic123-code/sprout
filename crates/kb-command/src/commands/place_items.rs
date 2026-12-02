//! 命令 place_items（拖文件 / 粘贴进白板）：把读好的一批条目（图片音视频、笔记、表格、过了导入管线的卡）摆上白板。
//! 落点先换算进鼠标下的框 into（和拖动松手同一份几何，kb-layout `space.rs`），在那个空间里从落点起往右排，前后两个之间空 `[space] pad`。
//! 根空间里按落点所在的区域放（同 new_card）。文件由调用方读好交来：命令层只管摆，不碰磁盘上的原文件。只归用户（带本机文件路径）。

use kb_domain::Id;
use kb_layout::space::Spaces;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step, Step};
use crate::{command::*, spot};

pub struct PlaceItems;

/// 一个条目（宽度用来排版：前后两个条目的间距按各自的宽算）。
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Item {
    Media { file: String, size: [f64; 2] },
    Note { title: String, body: String, kind: Option<String>, width: f64 },
    Sheet { title: String, headers: Vec<String>, rows: Vec<Vec<String>>, width: f64 },
    /// 过了导入管线的一张卡：先交它的步骤（新建、补来源记录；库里原样已有的没有步骤），再摆上来。
    Card { steps: Vec<Value>, node: Id, width: f64 },
}

#[derive(Deserialize)]
struct Args {
    items: Vec<Item>,
    at: [f64; 2],
    here: Option<Id>,
    into: Option<Id>,
    /// 只补来源记录、不摆新实例的步骤：排在最后，不打乱前面 "$N" 的序号，和摆东西同一次撤销。
    #[serde(default)]
    extra: Vec<Value>,
}

impl Command for PlaceItems {
    fn name(&self) -> &'static str {
        "place_items"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "把读好的一批条目（type = media / note / sheet / card）从落点起往右排着摆上白板。",
            &[
                ("items", array("条目；每个有 type 和该类型的字段（media: file、size；note: title、body、kind?、width；sheet: title、headers、rows、width；card: steps、node、width）", json!({ "type": "object", crate::schema::ARGS_MARK: true }))),
                ("at", pair("落点 [x, y]，在 here 空间里")),
                ("here", id("落点所在的框，不写是根空间")),
                ("into", id("鼠标落在的框，不写放根空间")),
                ("extra", array("排在最后的步骤（命令名 + 参数），只补记录、不摆东西", json!({ "type": "object", crate::schema::ARGS_MARK: true }))),
            ],
            &["items", "at"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (snap, s) = (cx.snap, &cx.settings.space);
        let geometry = s.geometry();
        let start = Spaces::of(snap, geometry).convert(a.here, a.into, a.at);
        let at = |pos: [f64; 2], extra: &[(&str, Value)]| spot::at_args(snap, s, pos, a.into, extra);
        let mut x = start[0];
        let mut prev = None::<f64>;
        let mut out: Vec<Step> = Vec::new();
        for item in &a.items {
            let w = match item {
                Item::Media { size, .. } => size[0],
                Item::Note { width, .. } | Item::Sheet { width, .. } | Item::Card { width, .. } => *width,
            };
            if let Some(pw) = prev {
                x += pw / 2.0 + geometry.pad + w / 2.0;
            }
            prev = Some(w);
            let pos = [x, start[1]];
            match item {
                Item::Media { file, size } => {
                    let mut args = at(pos, &[]);
                    args["file"] = json!(file);
                    args["size"] = json!(size);
                    out.push(step("attach", args));
                }
                Item::Note { title, body, kind, .. } => {
                    let idx = out.len();
                    let mut args = json!({ "title": title, "body": body, "status": "confirmed" });
                    if let Some(k) = kind {
                        args["kind"] = json!(k);
                    }
                    out.push(step("create", args));
                    out.push(step("place", at(pos, &[("node", json!(format!("${idx}"))), ("style", json!(null))])));
                }
                Item::Card { steps, node, .. } => {
                    for v in steps {
                        out.push(serde_json::from_value(v.clone()).map_err(|e| format!("导入步骤不对：{e}"))?);
                    }
                    out.push(step("place", at(pos, &[("node", json!(node)), ("style", json!(null))])));
                }
                Item::Sheet { title, headers, rows, .. } => {
                    let add_cols: Vec<Value> = headers.iter().enumerate().map(|(i, l)| json!({ "key": format!("c{}", i + 1), "label": l })).collect();
                    let add_rows: Vec<Value> = rows
                        .iter()
                        .map(|r| {
                            let cells: serde_json::Map<String, Value> = r.iter().enumerate().filter(|(_, v)| !v.is_empty()).map(|(i, v)| (format!("c{}", i + 1), Value::String(v.clone()))).collect();
                            json!({ "cells": cells })
                        })
                        .collect();
                    let mut args = at(pos, &[]);
                    args["title"] = json!(title);
                    args["add_cols"] = json!(add_cols);
                    args["add_rows"] = json!(add_rows);
                    out.push(step("update_sheet", args));
                }
            }
        }
        for v in &a.extra {
            out.push(serde_json::from_value(v.clone()).map_err(|e| format!("导入步骤不对：{e}"))?);
        }
        run_steps(cx, out)
    }
}
