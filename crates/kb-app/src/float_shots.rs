//! 浮条和右键菜单的离屏截图（`kb-app <库> --shots float <目录>`）：选中一张卡（一级）、展开颜色调色板、展开卡面（指着便利贴 = 预览）、
//! 选中区域、卡和区域混选、右键菜单；两种窗口加一档 200%。选中的卡摆在根空间右边并排（同 edge_note_shots.rs 的做法），区域取演示白板里第一个根上的框。
//! 浮条的改动只在内存里（预览），不写库。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Ui, Viewport};
use kb_theme::{PatchEdit, Theme};
use kb_ui::Input;

use crate::{
    board_act, board_menu::BoardMenu,
    float_bar::{FloatBar, In, options::Group, select::Sel},
    shots::{Env, SIZES, Shooter, plain},
};

/// 这一张截图的浮条摆法：展开哪一颗、指着哪个选项、是否同时开右键菜单。
struct Case {
    name: &'static str,
    selected: HashSet<Id>,
    expand: Option<Group>,
    point: Option<PatchEdit>,
    menu: bool,
    /// 右键菜单开在页脚"⋯"处（点它的那条路），不是卡中心。
    foot: bool,
    /// 镜头对准谁、缩放。
    focus: (Id, f64),
}

pub fn run(c: &Env) {
    let (snap, files, dir) = (&c.snap, c.files, c.dir);
    let theme = files.load().expect("主题有错");
    let mut base = Snapshot::clone(snap);
    let leaves: Vec<usize> = (0..base.instances.len()).filter(|&k| base.instances.iter().all(|j| j.parent != Some(base.instances[k].id))).take(3).collect();
    let right = base.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos[0]).fold(0.0, f64::max) + 3000.0;
    for (n, &k) in leaves.iter().enumerate() {
        base.instances[k].parent = None;
        base.instances[k].pos = [right + (n as f64 - 1.0) * 300.0, 0.0];
    }
    let card = base.instances[leaves[1]].id;
    // 左卡标为闪卡（T5 闪卡底边），右卡清空正文留标题（T7 无正文卡默认大标题占满）。
    // 左卡：长标题 + 色带（色带跟着标题长到几行）；写的是旧的"色带皮肤"，看旧卡读成标题装饰后是不是还一样。
    if let Some(n) = base.nodes.get_mut(&base.instances[leaves[0]].node) {
        n.title = "这是一个特别长的标题用来看色带会不会跟着标题一起长高而不是让字掉到带子外面".into();
    }
    base.instances[leaves[0]].style = Some("skin = \"header-band\"".into());
    let long = base.instances[leaves[0]].id;
    let left_node = base.instances[leaves[0]].node;
    kb_domain::prop::set(base.props.entry(left_node).or_default(), kb_domain::deck::MARK, Some("true".into()));
    let right_node = base.instances[leaves[2]].node;
    if let Some(rn) = base.nodes.get_mut(&right_node) {
        if rn.title.is_empty() {
            rn.title = "仅标题卡片".into();
        }
        rn.body.clear();
    }
    // 选中的卡写一行出处，页脚（出处 … ⋯）才有内容可画，"⋯"的命中框才有。
    let node = base.instances[leaves[1]].node;
    base.nodes.get_mut(&node).expect("实例的节点在库里").body.push_str("
— 出处");
    // 页脚功能名（概念卡才写）：类型菜单从它那里开。
    base.nodes.get_mut(&node).expect("实例的节点在库里").kind = "concept".into();
    // 区域：根空间里第一个有孩子的实例；再找/造两块用于截黑板（三档深色）与白板（固定材质无颜色行）。
    let regions: Vec<Id> = base.instances.iter().filter(|i| i.parent.is_none() && base.instances.iter().any(|j| j.parent == Some(i.id))).map(|i| i.id).collect();
    let region = *regions.first().expect("演示库里有区域");
    let region_bb = *regions.get(1).unwrap_or(&region);
    let region_wb = *regions.get(2).unwrap_or(&region);
    if region_bb != region {
        if let Some(i) = base.instances.iter_mut().find(|i| i.id == region_bb) {
            i.style = Some("frame = \"blackboard\"\ntint = \"navy\"".into());
        }
    }
    if region_wb != region && region_wb != region_bb {
        if let Some(i) = base.instances.iter_mut().find(|i| i.id == region_wb) {
            i.style = Some("frame = \"whiteboard\"".into());
        }
    }
    // 选中的卡真带着引用类型的快照：标题选项的缩样仍是中性卡，不跟着带引号（样子只显示自己这一项）。
    let mut quoted = base.clone();
    quoted.instances.iter_mut().find(|i| i.id == card).expect("实例在库里").style = Some("skin = \"quote-frame\"".into());
    let quoted = &Arc::new(quoted);
    let snap = &Arc::new(base);
    let sticky = PatchEdit::Face(Some("sticky".into()));
    let cases = [
        Case { name: "card", selected: [card].into(), expand: None, point: None, menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "color", selected: [card].into(), expand: Some(Group::Color), point: None, menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "face", selected: [card].into(), expand: Some(Group::Face), point: Some(sticky), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "heading", selected: [card].into(), expand: Some(Group::Heading), point: Some(PatchEdit::Heading(Some("mark".into()))), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "heading-band", selected: [card].into(), expand: Some(Group::Heading), point: Some(PatchEdit::Heading(Some("band".into()))), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "heading-big", selected: [card].into(), expand: Some(Group::Heading), point: Some(PatchEdit::Heading(Some("big".into()))), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "type", selected: [card].into(), expand: Some(Group::Type), point: Some(PatchEdit::Skin(Some("quote-frame".into()))), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "type-todo", selected: [card].into(), expand: Some(Group::Type), point: Some(PatchEdit::Skin(Some("todo".into()))), menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "size", selected: [card].into(), expand: Some(Group::Size), point: None, menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "band-long", selected: [long].into(), expand: Some(Group::Heading), point: None, menu: false, foot: false, focus: (long, 1.0) },
        Case { name: "heading-quote", selected: [card].into(), expand: Some(Group::Heading), point: None, menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "region-cover", selected: [region].into(), expand: Some(Group::Cover), point: None, menu: false, foot: false, focus: (region, 0.12) },
        Case { name: "region-cover-open", selected: [region].into(), expand: Some(Group::Cover), point: Some(PatchEdit::Cover(None)), menu: false, foot: false, focus: (region, 0.2) },
        Case { name: "more", selected: [card].into(), expand: Some(Group::More), point: None, menu: false, foot: false, focus: (card, 1.0) },
        Case { name: "region", selected: [region].into(), expand: None, point: None, menu: false, foot: false, focus: (region, 0.25) },
        Case { name: "region-style", selected: [region].into(), expand: Some(Group::Style), point: Some(PatchEdit::Frame(Some("grid".into()))), menu: false, foot: false, focus: (region, 0.25) },
        Case { name: "region-style-blackboard", selected: [region_bb].into(), expand: Some(Group::Style), point: None, menu: false, foot: false, focus: (region_bb, 0.25) },
        Case { name: "region-style-whiteboard", selected: [region_wb].into(), expand: Some(Group::Style), point: None, menu: false, foot: false, focus: (region_wb, 0.25) },
        Case { name: "mixed", selected: [card, region].into(), expand: None, point: None, menu: false, foot: false, focus: (card, 0.6) },
        Case { name: "region-more", selected: [region].into(), expand: Some(Group::More), point: None, menu: false, foot: false, focus: (region, 0.25) },
        Case { name: "region-heading", selected: [region].into(), expand: Some(Group::Heading), point: Some(PatchEdit::Cover(Some("mark".into()))), menu: false, foot: false, focus: (region, 0.25) },
        Case { name: "menu-foot", selected: [card].into(), expand: None, point: None, menu: true, foot: true, focus: (card, 1.0) },
        Case { name: "menu", selected: [card].into(), expand: None, point: None, menu: true, foot: false, focus: (card, 1.0) },
        Case { name: "multi-more", selected: [long, card].into(), expand: Some(Group::More), point: None, menu: false, foot: false, focus: (card, 0.8) },
        Case { name: "multi-menu", selected: [long, card].into(), expand: None, point: None, menu: true, foot: false, focus: (card, 0.8) },
    ];
    let mut s = Shooter::new(snap, dir);
    // 浮条的图标钮要在 200% 下也看一眼（只有这一组多出一种窗口）。
    for size in SIZES.into_iter().chain([(2560, 1440, 2.0)]) {
        let tag = crate::shots::tag(size);
        for case in &cases {
            let pos = snap.instance(case.focus.0).expect("镜头对准的实例在库里").pos;
            let mut v = Viewport { pan: [0.0, 0.0], zoom: case.focus.1, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(pos);
            let snap = if case.name == "heading-quote" { quoted } else { snap };
            shoot(&mut s, snap, &theme, v, size, case, &format!("{tag}-{}", case.name));
        }
    }
}

/// 白板画两帧（知道选中物画在哪）→ 摆浮条（指着的选项变成预览）→ 白板带着预览再画几帧（样式有过渡）→ 叠上浮条和菜单存下来。
fn shoot(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, v: Viewport, size: (u32, u32, f64), case: &Case, name: &str) {
    let dpr = size.2 as f32;
    let win = [size.0 as f32, size.1 as f32];
    let mut stage = Shooter::stage(v);
    let ui = Ui { selected: &case.selected, ..plain(None) };
    stage.draw(snap, theme, &ui, 0.0);
    stage.draw(snap, theme, &ui, 0.0);
    let mut bar = FloatBar::default();
    let mut menu = BoardMenu::default();
    let input = Input::default();
    let mut st = kb_ui::UiState::default();
    // 菜单是第二帧才开的，同一时刻存图：关掉过渡，不然弹层还停在刚开始的透明状态。
    st.set_reduced(true);
    let mut place = |bar: &mut FloatBar, menu: &mut BoardMenu, stage: &crate::stage::Stage| {
        let mut kui = kb_ui::Ui::new(theme, &mut st, &input, dpr, 0.0);
        bar.frame(&mut kui, &In { theme, board: &stage.board, snap, selected: &case.selected, d: dpr, side: 0.0, win, pointer: None, now: 0.0, reduced: true });
        menu.frame(&mut kui, theme, dpr, [0.0, 0.0, win[0], win[1]]);
        kui.finish().list.items
    };
    place(&mut bar, &mut menu, &stage);
    if let Some(g) = case.expand {
        bar.expand(g, theme);
    }
    if let Some(e) = case.point.clone() {
        bar.point_at(e);
    }
    if case.menu {
        let mut sel = Sel::default();
        sel.refresh(snap, theme, &stage.board, &case.selected);
        let centre = |r: kb_scene::draw::Rect| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let dot = stage.board.hits().more_rect(case.focus.0).zip(stage.board.index().rect(case.focus.0));
        let at = match dot.filter(|_| case.foot) {
            Some((m, card)) => [centre(m)[0], card[3]],
            None => stage.board.index().bounds(&case.selected).map_or([win[0] / 2.0, win[1] / 2.0], centre),
        };
        let mut targets: Vec<Id> = sel.targets.iter().copied().collect();
        targets.sort();
        menu.open(at, board_act::menu(&sel), targets, sel.single);
    }
    place(&mut bar, &mut menu, &stage);
    // 预览生效后白板再画几帧：样式有过渡，走完再存。
    let preview = bar.preview().cloned();
    let ui = Ui { selected: &case.selected, preview: preview.as_ref(), ..plain(None) };
    for now in [1.0, 2.0] {
        stage.draw(snap, theme, &ui, now);
    }
    let mut list = stage.draw(snap, theme, &ui, 3.0).list;
    let items = place(&mut bar, &mut menu, &stage);
    list.items.extend(items);
    s.save(name, &list, [size.0, size.1]);
}
