//! 命令 new_sheet（工具条"表格"）：在落点新建一个可编辑表格组件（3 列 × 2 行空表，点格子即改、点 + 加行列），
//! 落在展开的框里就进那个框，和 new_card 同一个判断、同一个换坐标。默认标题和列名是这里的规则，界面不再手拼。

use kb_domain::Id;
use kb_layout::space::Spaces;
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::{command::*, spot};

pub struct NewSheet;

const TITLE: &str = "新表格";
const COLS: [&str; 3] = ["列 1", "列 2", "列 3"];
const ROWS: usize = 2;

#[derive(Deserialize)]
struct Args {
    pos: [f64; 2],
    here: Option<Id>,
    into: Option<Id>,
}

impl Command for NewSheet {
    fn name(&self) -> &'static str {
        "new_sheet"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("在落点新建一个空表格（3 列 2 行）。", &[("pos", pair("落点 [x, y]，在 here 空间里")), ("here", id("落点所在的框，不写是根空间")), ("into", id("放进哪个框，不写放根空间"))], &["pos"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let pos = Spaces::of(cx.snap, cx.settings.space.geometry()).convert(a.here, a.into, a.pos);
        let cols: Vec<Value> = COLS.iter().map(|l| json!({ "label": l })).collect();
        let rows: Vec<Value> = (0..ROWS).map(|_| json!({ "cells": {} })).collect();
        let at = spot::at_args(cx.snap, &cx.settings.space, pos, a.into, &[("title", json!(TITLE)), ("add_cols", json!(cols)), ("add_rows", json!(rows))]);
        run_steps(cx, vec![step("update_sheet", at)])
    }
}
