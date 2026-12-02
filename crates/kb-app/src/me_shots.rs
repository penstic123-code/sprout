//! 个人页的离屏截图（`--shots me`）：`me/<尺寸>-me.png`（另有 `-me-notice`、`-me-notice-undo`：全局状态条两种），两种窗口，左边是（空的）聊天面板。
//! 窗口里的数来自命令线程（`note_stats`、`usage_days`）；截图不开库，按命令回答的样子编一份有来历的数（近一年天天记、前面三成的天空着、
//! 最近 37 天连续，本月每天对话起伏、整理每晚一次），区域名和色板取打开的快照（`--fake` 的六个区域），同走 me_data.rs 读进来。

use serde_json::{Value, json};

use kb_ui::{Input, UiState};

use crate::{
    layers::{self, Pass},
    me_data::MeData,
    measure::Measure,
    page::{Nav, Opens},
    shots::{NARROW, SIZES, Shooter},
};

/// 编数用的今天（和样张同一天，截图可复现）。
const TODAY: &str = "2026-11-25";
const STREAK: usize = 37;

pub fn run(c: &crate::shots::Env) {
    let theme = &c.files.load().expect("主题有错");
    let s = &mut Shooter::new(&c.snap, c.dir);
    let data = MeData::read(&notes(&c.snap), &usage());
    for (w, h, dpr) in SIZES.into_iter().chain([NARROW]) {
        let win = [w as f32, h as f32];
        let mut nav = Nav::new();
        nav.mark(Opens::Page(1));
        let (mut st, mut m) = (UiState::default(), Measure::default());
        let input = Input::default();
        let mut pane = crate::chat::ChatPane::default();
        let area = layers::board_area(theme, pane.side(theme, win[0] / dpr as f32), win, dpr as f32);
        // 画几秒，让导航"我"拿起来的过渡走完，只存最后一帧。
        let mut list = None;
        for k in 0..120 {
            let pass = Pass { theme, input: &input, dpr: dpr as f32, now: k as f64 / 60.0, reduced: false, win, search: None, zen: false, peek: false };
            let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| {
                crate::me_page::draw(ui, theme, &c.snap, &data, area, win, dpr as f32, &mut m);
                layers::chat(ui, &mut pane, &c.snap, theme, win, dpr as f32)
            });
            list = Some(out.list);
        }
        s.save(&format!("{w}x{h}-me"), &list.expect("画过"), [w, h]);
        // 全局状态条（notice.rs）：一句话、"已…"加撤销图标各一张。
        for (name, undo) in [("notice", false), ("notice-undo", true)] {
            nav.notice.show("已移到收集盒", undo);
            let pass = Pass { theme, input: &input, dpr: dpr as f32, now: 3.0, reduced: false, win, search: None, zen: false, peek: false };
            let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| {
                crate::me_page::draw(ui, theme, &c.snap, &data, area, win, dpr as f32, &mut m);
                layers::chat(ui, &mut pane, &c.snap, theme, win, dpr as f32)
            });
            s.save(&format!("{w}x{h}-me-{name}"), &out.list, [w, h]);
        }
    }
}

/// 确定性的随机数（同 fake.rs 的 xorshift），每次一样。
fn rng(mut x: u64) -> impl FnMut() -> f64 {
    move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % 10_000) as f64 / 10_000.0
    }
}

/// `note_stats` 的回答。
fn notes(snap: &kb_domain::Snapshot) -> Value {
    let mut r = rng(11);
    let days: Vec<u64> = (0..371)
        .rev()
        .map(|ago| {
            let v = r();
            if ago < STREAK { 1 + (v * v * 9.0) as u64 } else if v < 0.3 { 0 } else { (v * v * 10.0) as u64 }
        })
        .collect();
    let month: u64 = days[days.len() - 25..].iter().sum();
    let mut regions: Vec<_> = snap.regions.values().collect();
    regions.sort_by_key(|g| g.id);
    let counts = [312, 274, 186, 158, 131, 96];
    let regions: Vec<Value> = regions.iter().zip(counts).map(|(g, n)| json!({ "id": g.id, "name": g.name, "count": n })).collect();
    json!({ "today": TODAY, "total": 1284, "month": month, "streak": STREAK, "days": days, "regions": regions })
}

/// `usage_days` 的回答：本月 1–25 号，每天对话一行、整理一行。
fn usage() -> Value {
    let mut r = rng(7919);
    let days: Vec<Value> = (1..=25)
        .flat_map(|d| {
            let day = format!("2026-11-{d:02}");
            let chat = 0.15 + r() * 0.95;
            let routine = 0.3 + r() * 0.08;
            [
                json!({ "day": day, "task": "chat", "model": "claude-sonnet-5-5", "requests": (chat * 18.0) as u64, "input": (chat * 60_000.0) as u64, "cache_write": 0, "cache_read": (chat * 20_000.0) as u64, "output": (chat * 4_000.0) as u64, "cost": chat }),
                json!({ "day": day, "task": "routine", "model": "claude-haiku-5-5", "requests": 1, "input": 30_000, "cache_write": 0, "cache_read": 2_000, "output": 1_200, "cost": routine }),
            ]
        })
        .collect();
    json!({ "days": days })
}
