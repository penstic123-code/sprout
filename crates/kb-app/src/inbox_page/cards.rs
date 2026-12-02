//! 收集盒页一张卡的摆、点、画：命中块（卡、去处色签、悬停的「放到…」钮）、飞走过渡、右键、画卡。
//! 页面（mod.rs）只管一组一组走，每张露着的卡交给 `draw`。

use std::collections::HashSet;

use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Flags, Icon, Ui, geom::contains};

use super::{Drawer, id, Inbox, place, what};
use crate::{card_face as card, card_looks::Looks, measure::Measure, overlays::PageIn, paint};

/// 一页的卡共用的只读东西（每帧摆一份）。
pub(super) struct Cards<'a> {
    pub f: &'a PageIn<'a>,
    pub data: &'a Inbox,
    pub looks: &'a Looks,
    pub layouts: &'a card::Layouts<(usize, usize)>,
    pub flying: &'a HashSet<kb_domain::Id>,
    /// 页面可见的那一块（屏外的卡不画）。
    pub page: Rect,
    /// 指针在最上层（盖着的东西没挡住）时的位置。
    pub over: Option<[f32; 2]>,
    /// 主题视图：卡角注带日期。
    pub topics: bool,
    /// 飞走过渡和它的样子（scale、size）。
    pub fly: kb_theme::Transition,
    pub fly_to: &'a kb_theme::NodeStyle,
}

/// 摆、点、画第 i 组的第 k 张卡（rect r）；`context` 记这一帧右键点在哪张卡上，`shown` 记摆了点按块的卡。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(c: &Cards, ui: &mut Ui, out: &mut Vec<Prim>, motion: &mut Motion<f32>, measure: &mut Measure, shown: &mut Vec<(usize, usize, Rect)>, context: &mut Option<(kb_domain::Id, [f32; 2])>, i: usize, k: usize, dr: &Drawer, np: &place::NodePlace, r: &Rect) {
    let Cards { f, data, looks, layouts, flying, page, over, topics, fly, fly_to } = *c;
    let (theme, d) = (f.theme, f.dpr);
    // 屏外的不画（一千张卡不是每帧都摆上去）。
    if r[3] < page[1] || r[1] > page[3] {
        return;
    }
    let (Some(w), Some(l)) = (dr.entries.get(k).and_then(|e| what(data, *e)), layouts.get(&(i, k))) else { return };
    // 飞走：0 → 1，走完就不画（数据回来时它本来就不在了）。
    let flown = if flying.contains(&w.id()) { motion.drive_from(w.id().0 as u64, 0.0, 1.0, fly, f.now) } else { 0.0 };
    if flown >= 1.0 {
        return;
    }
    let l = l.at(*r);
    let hover = flown == 0.0 && over.is_some_and(|q| contains(*r, q));
    if hover && f.input.context && let (card::What::Card(it), Some(q)) = (&w, over) {
        *context = Some((it.id, q));
    }
    // 色签压在卡上：先摆它，按下才归它。
    let chip = (l.dest != [0.0; 4] && flown == 0.0 && np.settled).then(|| ui.hit(id("dest").child(i).child(k), l.dest, "inbox_dest", Flags::default(), Cursor::Hand).fill.0);
    // 悬停出"放到…"图标钮（名字悬停才出）：摆在角注行右端，有去处色签就让在它左边；命中先摆它（按下才归它），
    // 画要等卡画完（不然卡纸盖住它）。
    let mut put_btn = None;
    if hover && np.settled && let card::What::Card(_) = w {
        let side = ui.size("icon_button");
        // 没有角注行的卡（普通文字卡）：钮坐在右上角、底边贴着内边距的上沿，字从内边距里面起，钮压不到字，悬停也不挪版面。
        let at = if l.row[3] > l.row[1] {
            let right = if l.dest == [0.0; 4] { l.row[2] } else { l.dest[0] };
            let cy = (l.row[1] + l.row[3]) / 2.0;
            [right - side[0], cy - side[1] / 2.0, right, cy + side[1] / 2.0]
        } else {
            [l.row[2] - side[0] + (l.row[1] - l.rect[1]) / 2.0, l.row[1] - side[1], l.row[2] + (l.row[1] - l.rect[1]) / 2.0, l.row[1]]
        };
        let put = id("put").child(i).child(k);
        put_btn = Some((put, at, ui.hit(put, at, "icon_button", Flags::default(), Cursor::Hand)));
    }
    if np.settled {
        ui.cursor_over(*r, Cursor::Arrow);
        ui.hit(id("card").child(i).child(k), *r, "inbox_card", Flags::default(), Cursor::Arrow);
        shown.push((i, k, *r));
    }
    let region = match w {
        card::What::Card(it) => it.tint.as_deref(),
        card::What::Board(_) => None,
    };
    if flown > 0.0 {
        // 绕卡中心缩到 scale、再往右上挪 size（kurbo 仿射：x' = s·x + (1 - s)·cx + dx）。
        let s = 1.0 + (fly_to.scale - 1.0) * flown;
        let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let [dx, dy] = fly_to.size.map(|v| v * d * flown);
        out.push(Prim::Layer { clip: page, alpha: 1.0 - flown, transform: [s, 0.0, 0.0, s, (1.0 - s) * c[0] + dx, (1.0 - s) * c[1] + dy] });
    }
    card::draw(out, theme, &w, &card::Paint { snap: f.snap, looks, l: &l, hover, tint: region, tray: false, dated: topics, chip }, d);
    if flown > 0.0 {
        out.push(Prim::Unlayer);
    }
    ui.prims(std::mem::take(out));
    if let Some((put, at, st)) = put_btn {
        paint::sheet(out, at, &st, d);
        card::icon_prims(out, theme, Icon::FolderMove, at, st.title.color.alpha(st.title.opacity * st.opacity), d);
        ui.prims(std::mem::take(out));
        let tag = ui.size("toolbar_tag")[1];
        ui.hover_tag(put, at, [(at[0] + at[2]) / 2.0, at[3] + tag], theme.toolbar.tag("put"), "toolbar_tag", measure);
    }
}
