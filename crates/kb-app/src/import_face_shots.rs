//! 真实导入以后卡面摘要在各处长什么样（`kb-app <库> --shots import <目录>`，库先用 `kb <库> import` 导好）：
//! 目录视图的"导入的资料"、全局搜索浮层、闪卡"从笔记选卡"弹层、白板收件托盘（展开库里的第一块收集盒白板）、主白板近看和远看。
//! 另出一张收集盒页滚到底的（开头几张在 chat_import_shots.rs）。数据全从这个库里读，只读（命令走 preview）。

use std::time::Duration;

use kb_domain::{Id, origin::Origin};
use kb_theme::Theme;
use kb_ui::Input;
use serde_json::json;

use crate::{
    chat::ChatPane,
    inbox_page::{Group, Inbox, InboxPage, Last},
    list_shots,
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    recall_page::Picker,
    search::Search,
    shots::{Env, Rig, SIZES, Shooter, page_in, plain, tag},
    tray::{Expanded, Tray},
};

/// 搜索浮层搜的词：造数据时放在一段对话的小节标题后面。
const QUERY: &str = "番茄";

pub fn run(c: &Env) {
    let (Some(engine), Some(root)) = (c.engine, c.folder.clone()) else { return };
    let theme: Theme = c.files.load().expect("主题有错");
    let snap = engine.store().snapshot();
    let ctx = kb_command::Ctx::new(kb_domain::Actor::User);
    let ask = |name: &str, args| engine.preview(name, args, &ctx).expect(name);
    let inbox = Inbox::read(&ask("inbox", json!({ "group": Group::Created.arg() })));
    let found = ask("search", json!({ "query": QUERY }));
    let mut imported: Vec<Id> = snap.props.iter().filter(|(_, p)| Origin::of(p).is_some()).map(|(id, _)| *id).collect();
    imported.sort();
    let mut s = Shooter::new(&snap, c.dir);
    s.images(root);
    for size in SIZES {
        let tag = tag(size);
        let dim = [size.0, size.1];
        let (d, win) = (size.2 as f32, [size.0 as f32, size.1 as f32]);

        let mut list = list_shots::Shot::new(&theme, size, snap.clone(), None);
        list.list.reveal(imported.clone().into());
        list.shoot(&mut s, &format!("{tag}-list"));

        let mut search = Search::default();
        search.show(false);
        search.query = QUERY.into();
        search.found(QUERY.into(), crate::search::hits(&found), Vec::new(), &snap, &theme, None);
        let mut rig = Rig::new(Nav::new(), ChatPane::default());
        rig.search = Some(search);
        let input = Input::default();
        let f = PageIn { reduced: true, ..page_in(&theme, &snap, &input, size) };
        rig.frame(&f, false, |_| false);
        let (out, _) = rig.frame(&f, false, |_| false);
        s.save(&format!("{tag}-search"), &out.list, dim);

        let mut picker = Picker::open(None, "收集盒".into());
        picker.query = QUERY.into();
        let mut rig = Rig::new(Nav::new(), ChatPane::default());
        // 筛选在后台线程：画到它回来为止。
        loop {
            let (_, busy) = rig.frame(&f, false, |ui| picker.frame(ui, &theme, &snap, win, &input, None, d));
            if !busy {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let (out, _) = rig.frame(&f, false, |ui| picker.frame(ui, &theme, &snap, win, &input, None, d));
        s.save(&format!("{tag}-picker"), &out.list, dim);

        for (name, zoom) in [("board", 0.8), ("board-far", 0.2)] {
            s.shoot(&format!("{tag}-{name}"), &theme, &[(s.view(size, zoom), plain(None), 0.0)]);
        }

        // 收集盒页滚到底：chat_import_shots.rs 那张只看得到开头几张。
        let mut page = InboxPage::default();
        page.show();
        page.fill(inbox.clone(), Last::default(), snap.rev);
        let mut nav = Nav::new();
        nav.mark(Opens::Inbox);
        let mut rig = Rig::new(nav, ChatPane::default());
        let at = Some([win[0] * 0.6, win[1] * 0.6]);
        let mut bottom = None;
        for k in 0..240 {
            let input = Input { pointer: at, wheel: if (2..30).contains(&k) { 400.0 } else { 0.0 }, ..Input::default() };
            let f = PageIn { now: f64::from(k) / 60.0, ..page_in(&theme, &snap, &input, size) };
            let (out, _) = rig.frame(&f, false, |ui| page.frame(ui, &f));
            page.handle(&out.events, &f);
            bottom = Some(out.list);
        }
        s.save(&format!("{tag}-inbox-end"), &bottom.expect("画过帧"), dim);

        let base = Shooter::stage(s.view(size, 0.8)).draw(&snap, &theme, &plain(None), 0.0).list;
        let mut page = InboxPage::default();
        page.fill(inbox.clone(), Last::default(), snap.rev);
        let Some(board) = inbox.boards.first() else { continue };
        let mut tray = Tray::default();
        tray.toggle();
        tray.expanded = Some(Expanded { name: board.name.clone(), region: board.region, frame: board.frame });
        let mut rig = Rig::new(Nav::new(), ChatPane::default());
        let mut now = 0.0;
        // 升起走完（第二帧起命中表才有托盘，所以多走几帧）。
        let mut list = None;
        for _ in 0..120 {
            let input = Input::default();
            let f = PageIn { now, unix: crate::inbox_shots::now(), ..page_in(&theme, &snap, &input, size) };
            tray.rise(&theme, now, false);
            list = Some(rig.frame(&f, false, |ui| tray.frame(ui, &mut page, &f, false)).0.list);
            now += 1.0 / 60.0;
        }
        let mut under = base;
        under.items.extend(list.expect("画过帧").items);
        s.save(&format!("{tag}-tray"), &under, dim);
    }
}
