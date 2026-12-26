//! 导入的对话的离屏截图（`kb-app <库> --shots import <目录>`，design/inbox.md 5.3）：要一个真知识库（导入过对话、摘过几轮）。
//! 两种窗口各两张：收集盒页（命令线程同一条 `inbox` 回答）；对话在编辑页上读、回跳到一张摘录摘的那一轮。
//! 没有命令线程：页面直接喂数据，每帧和窗口里同一条路（layers::run）。

use std::time::Duration;

use kb_domain::{Excerpt, RelationKind, excerpt};
use kb_theme::Theme;
use kb_ui::{Input, UiState};
use serde_json::json;

use crate::{
    chat::ChatPane,
    float_window::{self, FloatWindows},
    inbox_page::{Group, InboxPage, Inbox, Last},
    layers::{self, Pass},
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    page_doc::Origin,
    shots::{Env, Rig, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let (Some(engine), Some(root)) = (c.engine, c.folder.clone()) else {
        eprintln!("对话截图要一个知识库（kb-app <库> --shots import <目录>）");
        return;
    };
    let theme: Theme = c.files.load().expect("主题有错");
    let snap = engine.store().snapshot();
    // 只读的回答用 preview 取（只算 plan、不写）：写入只经 ops.rs 的命令线程。
    let ctx = kb_command::Ctx::new(kb_domain::Actor::User);
    let inbox = Inbox::read(&engine.preview("inbox", json!({ "group": Group::Created.arg() }), &ctx).expect("inbox"));
    let last = Last::read(&engine.preview("last_organize", json!({}), &ctx).expect("last_organize"));
    // 第一张摘了某一轮的摘录：回跳到它指着的对话、那一轮。
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    let cited = snap.relations.iter().filter(|r| r.kind == kind).find_map(|r| Some((r.to, Excerpt::of(snap.props.get(&r.from)?)?.turn?)));
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut nav = Nav::new();
        nav.mark(Opens::Inbox);
        let mut page = InboxPage::default();
        page.show();
        page.fill(inbox.clone(), last.clone(), snap.rev);
        let mut cover = Rig::new(nav, ChatPane::default());
        let input = Input::default();
        let f = PageIn { reduced: true, ..crate::shots::page_in(&theme, &snap, &input, size) };
        let mut list = None;
        for _ in 0..2 {
            list = Some(cover.frame(&f, false, |ui| page.frame(ui, &f)).0.list);
        }
        s.save(&format!("{tag}-inbox"), &list.expect("画了两帧"), [size.0, size.1]);

        let Some((book, turn)) = cited else { continue };
        let (w, h, dpr) = (size.0 as f32, size.1 as f32, size.2 as f32);
        let (mut ui, mut nav, mut view) = (UiState::default(), Nav::new(), FloatWindows::default());
        view.open_turn(book, Origin::Note, turn);
        let sk = crate::sketch::Sketcher::default();
        let area = layers::board_area(&theme, Some(layers::chat_open(&theme)), [w, h], dpr);
        // 画到页取回来、滑到那一轮、过渡走完。
        let mut now = 0.0;
        let list = loop {
            let input = Input::default();
            let pass = Pass { theme: &theme, input: &input, dpr, now, reduced: false, win: [w, h], search: None, zen: false, peek: false };
            let f = float_window::In {
                theme: &theme,
                snap: &snap,
                area,
                win: [w, h],
                input: &input,
                root: Some(&root),
                dpr,
                now,
                reduced: false,
                target: kb_ai::Target::Main,
                space_cfg: crate::vault::default_space(),
                main_board: "main",
                sounds: Default::default(),
                layer: layers::FLOAT,
                sk: &sk,
                mentions: None,
                window: None,
            };
            let mut busy = false;
            let (_, out) = layers::run(&pass, &mut ui, &mut nav, |ui| busy = view.frame(ui, &f));
            now += 1.0 / 60.0;
            if !busy && now > 1.5 {
                break out.list;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        s.save(&format!("{tag}-turn"), &list, [size.0, size.1]);
    }
}
