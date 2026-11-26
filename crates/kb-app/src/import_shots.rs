//! 导入导出界面的离屏截图（`kb-app --fake --shots import <目录>`，ui-redesign.md「导入导出规矩」，对照样张 `?s=inbox&v=j&m=drop`、`&m=importing`、`?s=settings&v=j&m=exporting`）：
//! 收集盒页上的三种状态（平时、拖进来的蒙层、导入进度行、出错）和设置页导出一节的三态（钮 / 跑着 / 做完），两种窗口各一套。
//! 没有命令线程和后台线程：状态直接装进页面。每帧和窗口里同一条路（layers::run）。

use std::sync::Arc;

use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    chat::ChatPane,
    drop_overlay,
    inbox_page::{Group, In, InboxPage},
    inbox_shots::{fake, now, regions},
    layers::{self, Pass},
    page::{Nav, Opens},
    settings_shots,
    shots::{Env, SIZES, Shooter},
    transfer::Phase,
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let snap = Arc::new(regions());
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        inbox(&mut s, &theme, size, &snap, Phase::Idle, None, &format!("{tag}-drop"));
        inbox(&mut s, &theme, size, &snap, Phase::Running { done: 12, total: 40 }, None, &format!("{tag}-importing"));
        inbox(&mut s, &theme, size, &snap, Phase::Failed("读不了 旧笔记.zip".into()), None, &format!("{tag}-failed"));
        let dir = std::path::PathBuf::from("D:/导出/知识库");
        for (name, phase) in [("idle", Phase::Idle), ("exporting", Phase::Running { done: 120, total: 480 }), ("exported", Phase::Exported(dir.clone()))] {
            let d = dir.clone();
            settings_shots::shoot(&mut s, &theme, &c.files.style, size, f32::MAX, &format!("{tag}-export-{name}"), &move |p| p.export.fill(d.clone(), phase.clone()));
        }
    }
}

/// 收集盒页一张：import 是进度行的状态；hover 有值时盖上拖进来的蒙层（"-drop" 那张用 3 个文件；其余没有）。
fn inbox(s: &mut Shooter, theme: &Theme, size: (u32, u32, f64), snap: &Arc<kb_domain::Snapshot>, import: Phase, hover: Option<usize>, name: &str) {
    let (w, h, dpr) = size;
    let (win, d) = ([w as f32, h as f32], dpr as f32);
    let hover = hover.or_else(|| name.ends_with("-drop").then_some(3));
    let mut nav = Nav::new();
    nav.current = nav.rows.iter().position(|r| matches!(r.opens, Opens::Inbox)).expect("页面表里有收集盒");
    let mut page = InboxPage::default();
    page.show();
    let (data, last) = fake(Group::Created);
    page.fill(data, last, 0);
    page.import = import;
    let mut pane = ChatPane { inbox_waiting: true, ..ChatPane::default() };
    let input = Input::default();
    let pass = Pass { theme, input: &input, dpr: d, now: 0.0, reduced: true, win, search: None, zen: false };
    let f = In { theme, area: layers::board_area(theme, false, win, d), pointer: None, dpr: d, now: 0.0, unix: now(), snap };
    let mut ui = UiState::default();
    let mut list = None;
    for _ in 0..2 {
        let (_, out) = layers::run(&pass, &mut ui, &mut nav, |ui| {
            ui.layer(layers::CHAT, |ui| pane.frame(ui, snap, theme, win, d));
            ui.layer(layers::INBOX, |ui| page.frame(ui, &f));
            if let Some(n) = hover {
                drop_overlay::frame(ui, theme, win, d, n);
            }
        });
        list = Some(out.list);
    }
    s.save(name, &list.expect("画了两帧"), [w, h]);
}
