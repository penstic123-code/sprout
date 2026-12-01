//! 导入导出界面的离屏截图（`kb-app --fake --shots import <目录>`，ui-redesign.md「导入导出规矩」，对照样张 `?s=inbox&v=j&m=drop`、`&m=importing`、`?s=settings&v=j&m=exporting`）：
//! 收集盒页上的几种状态（拖进来的蒙层、导入菜单、清点中、确认、什么都导不了的确认、进度行、结果、出错）和设置页导出一节的三态（钮 / 跑着 / 做完），两种窗口各一套。
//! 没有命令线程和后台线程：状态直接装进页面。每帧和窗口里同一条路（layers::run）。

use std::sync::Arc;

use kb_import::Counts;
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    drop_overlay,
    inbox_page::{Group, InboxPage},
    inbox_shots::{fake, now, regions},
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    settings_shots,
    shots::{Rig, Env, SIZES, Shooter},
    transfer::{Asked, Outcome, Phase},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let snap = Arc::new(regions());
    for size in SIZES {
        let tag = crate::shots::tag(size);
        inbox(&mut s, &theme, size, &snap, Phase::Idle, None, &format!("{tag}-drop"));
        inbox(&mut s, &theme, size, &snap, Phase::Running { done: 12, total: 40 }, None, &format!("{tag}-importing"));
        inbox(&mut s, &theme, size, &snap, Phase::Failed("读不了 旧笔记.zip".into()), None, &format!("{tag}-failed"));
        inbox(&mut s, &theme, size, &snap, Phase::Idle, None, &format!("{tag}-menu"));
        inbox(&mut s, &theme, size, &snap, Phase::Scanning, None, &format!("{tag}-scanning"));
        let asked = |notes, chats, attachments, unknown| Phase::Confirm(Arc::new(Asked { sources: Vec::new(), counts: Counts { notes, chats, attachments, unknown } }));
        inbox(&mut s, &theme, size, &snap, asked(1284, 362, 97, 5), None, &format!("{tag}-confirm"));
        inbox(&mut s, &theme, size, &snap, asked(0, 0, 0, 2), None, &format!("{tag}-confirm-nothing"));
        let outcome = Outcome { added: 1627, skipped: 113, failures: ["旧笔记.zip", "扫描件.pdf", "录音.m4a"].map(|n| kb_import::Failure { path: n.into(), why: "文件已损坏，读不出来".into() }).to_vec(), cards: vec![kb_domain::Id(1)].into() };
        inbox(&mut s, &theme, size, &snap, Phase::Imported(Arc::new(outcome)), None, &format!("{tag}-result"));
        let dir = std::path::PathBuf::from("D:/导出/知识库");
        for (name, phase) in [("idle", Phase::Idle), ("exporting", Phase::Running { done: 120, total: 480 }), ("exported", Phase::Exported(dir.clone()))] {
            let d = dir.clone();
            settings_shots::shoot(&mut s, &theme, &c.files.style, size, f32::MAX, &format!("{tag}-export-{name}"), &move |p| p.export.fill(d.clone(), phase.clone()));
        }
    }
}

/// 收集盒页一张：import 是进度行的状态；hover 有值时盖上拖进来的蒙层（"-drop" 那张用 3 个文件；其余没有）。
fn inbox(s: &mut Shooter, theme: &Theme, size: (u32, u32, f64), snap: &Arc<kb_domain::Snapshot>, import: Phase, hover: Option<usize>, name: &str) {
    let hover = hover.or_else(|| name.ends_with("-drop").then_some(3));
    let mut nav = Nav::new();
    nav.mark(Opens::Inbox);
    let mut page = InboxPage::default();
    page.show();
    let (data, last) = fake(Group::Created);
    page.fill(data, last, 0);
    let mut cover = Rig::new(nav, ChatPane { inbox_count: Some(1), ..ChatPane::default() });
    let input = Input::default();
    let f = PageIn { unix: now(), reduced: true, import: &import, ..crate::shots::page_in(theme, snap, &input, size) };
    let mut list = None;
    for k in 0..3 {
        // 菜单贴着"导入"钮出：钮摆过一帧才知道在哪。
        if k == 1 && name.ends_with("-menu") {
            page.open_import_menu();
        }
        let (out, _) = cover.frame(&f, false, |ui| {
            let busy = page.frame(ui, &f);
            if let Some(n) = hover {
                drop_overlay::frame(ui, theme, f.win, f.dpr, n);
            }
            busy
        });
        list = Some(out.list);
    }
    s.save(name, &list.expect("画了几帧"), [size.0, size.1]);
}
