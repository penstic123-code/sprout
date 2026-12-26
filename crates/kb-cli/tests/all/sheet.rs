//! 表格组件（design/views.md「表格组件」）：update_sheet 建 / 填 / 加减行列、重开库读回、一次调用一次撤销。

use std::sync::Arc;

use kb_command::{Ctx, Engine};
use kb_domain::{sheet::Sheet, Actor, Id};
use kb_store::Vault;
use serde_json::{json, Value};

use crate::common;
use common::{remove, temp};

fn open(dir: &std::path::Path) -> Engine {
    Engine::new(Arc::new(Vault::open(dir).unwrap()), kb_command::Settings::load(None).unwrap())
}

#[test]
fn sheet_round_trip_and_undo() {
    let dir = temp("sheet");
    let e = open(&dir);
    let ctx = Ctx::new(Actor::Ai);
    let run = |e: &Engine, args: Value| e.exec("update_sheet", args, &ctx).unwrap();
    e.exec("create", json!({ "title": "甲" }), &ctx).unwrap();
    e.exec("place", json!({ "node": "甲", "region": "板", "new": true, "pos": [0.0, 0.0] }), &ctx).unwrap();
    let made = run(&e, json!({ "title": "账", "region": "板", "add_cols": [{ "key": "n", "label": "名" }, { "key": "d", "label": "日期" }], "add_rows": [{ "key": "r1", "cells": { "n": "茶", "d": "2026-11-30" } }, { "key": "r2" }] }));
    let id: Id = made["component"].as_str().unwrap().parse().unwrap();
    let filled = run(&e, json!({ "component": id, "set": [{ "row": "r2", "col": "n", "value": "米" }, { "row": "r1", "col": "d", "value": "" }], "add_rows": [{}], "remove": { "cols": ["d"] } }));
    assert!(e.exec("update_sheet", json!({ "component": id, "set": [{ "row": "nope", "col": "n", "value": "x" }] }), &ctx).is_err());

    drop(e);
    let e = open(&dir);
    let s: Sheet = serde_json::from_str(&e.store().snapshot().components[&id].data).unwrap();
    assert_eq!((s.rows.len(), s.cols.len(), s.cell("r2", "n"), s.cell("r1", "n")), (3, 1, "米", "茶"));

    e.exec("undo", json!({ "ops": [filled["op"]] }), &Ctx::new(Actor::User)).unwrap();
    let s: Sheet = serde_json::from_str(&e.store().snapshot().components[&id].data).unwrap();
    assert_eq!((s.rows.len(), s.cols.len(), s.cell("r1", "d")), (2, 2, "2026-11-30"));
    drop(e);
    remove(dir);
}
